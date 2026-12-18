use sha2::{Digest, Sha256};
use std::{
    fs, io,
    os::windows::{fs::MetadataExt, io::AsRawHandle},
    path::Path,
    ptr,
};
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::{
        Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, SECURITY_ATTRIBUTES,
    },
    System::Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId},
};

pub fn prepare(dir: &Path) -> io::Result<()> {
    match fs::create_dir(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let info = fs::symlink_metadata(dir)?;
    if !info.is_dir() || info.file_attributes() & 0x400 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

pub fn private_file(path: &Path, create: bool) -> io::Result<fs::File> {
    use std::os::windows::{ffi::OsStrExt, io::FromRawHandle};
    use windows_sys::Win32::{
        Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{
            CREATE_NEW, CreateFileW, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
            FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        },
    };
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    with_user_acl(|attrs| {
        // SAFETY: the path and attributes live through the call. File owns the handle.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                if create {
                    GENERIC_READ | GENERIC_WRITE
                } else {
                    GENERIC_READ
                },
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                attrs,
                if create { CREATE_NEW } else { OPEN_EXISTING },
                FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let file = unsafe { fs::File::from_raw_handle(handle) };
        let info = file.metadata()?;
        if !info.is_file() || info.file_attributes() & 0x400 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(file)
    })
}

fn name(dir: &Path) -> String {
    let hash = Sha256::digest(dir.as_os_str().as_encoded_bytes());
    let hash = hash.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!(r"\\.\pipe\arch-{hash}")
}

fn create(name: &str, first: bool) -> io::Result<NamedPipeServer> {
    with_user_acl(|attrs| {
        // SAFETY: attrs points to the live descriptor supplied by with_user_acl.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(name, ptr::from_mut(attrs).cast())
        }
    })
}

fn with_user_acl<T>(open: impl FnOnce(&mut SECURITY_ATTRIBUTES) -> io::Result<T>) -> io::Result<T> {
    // Protected DACL: only the object owner can connect. The default
    // owner of an elevated process can be Administrators, so use the
    // process token's user SID explicitly.
    let sid = user_sid(std::process::id())?;
    let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})\0").encode_utf16().collect();
    let mut descriptor = ptr::null_mut();
    // SAFETY: the string is NUL terminated and the descriptor is held
    // until the native call returns, then freed exactly once.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            ptr::null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut attrs = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let result = open(&mut attrs);
        LocalFree(descriptor);
        result
    }
}

fn user_sid(pid: u32) -> io::Result<String> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Security::{
            Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER,
            TokenUser,
        },
        System::Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    // SAFETY: successful handles are owned by RAII wrappers. The aligned
    // token buffer outlives its SID and the returned wide string is copied.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let process = OwnedHandle::from_raw_handle(handle);
        let mut token = ptr::null_mut();
        if OpenProcessToken(process.as_raw_handle(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut data = [0usize; 128];
        let mut len = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            data.as_mut_ptr().cast(),
            size_of_val(&data) as u32,
            &mut len,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut wide = ptr::null_mut();
        if ConvertSidToStringSidW((*data.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut wide) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut count = 0;
        while *wide.add(count) != 0 {
            count += 1;
        }
        let result = String::from_utf16_lossy(std::slice::from_raw_parts(wide, count));
        LocalFree(wide.cast());
        Ok(result)
    }
}

fn peer(pid: u32) -> io::Result<()> {
    if user_sid(pid)? != user_sid(std::process::id())? {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

pub struct Listener(NamedPipeServer, String);

impl Listener {
    pub fn bind(dir: &Path) -> io::Result<Self> {
        let name = name(dir);
        Ok(Self(create(&name, true)?, name))
    }

    pub async fn accept(&mut self) -> io::Result<Option<NamedPipeServer>> {
        self.0.connect().await?;
        let stream = std::mem::replace(&mut self.0, create(&self.1, false)?);
        let mut pid = 0;
        // SAFETY: the connected pipe is live and pid is writable.
        if unsafe { GetNamedPipeClientProcessId(stream.as_raw_handle(), &mut pid) } == 0
            || peer(pid).is_err()
        {
            return Ok(None);
        }
        Ok(Some(stream))
    }
}

pub async fn connect(dir: &Path) -> io::Result<NamedPipeClient> {
    let stream = ClientOptions::new().open(name(dir))?;
    let mut pid = 0;
    // SAFETY: the connected pipe is live and pid is writable.
    if unsafe { GetNamedPipeServerProcessId(stream.as_raw_handle(), &mut pid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    peer(pid)?;
    Ok(stream)
}
