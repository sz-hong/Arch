// Windows counterpart of key_prompt.m. Runs only in the short-lived arch-core
// helper, outside Studio's WebView.
#define UNICODE
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

enum { FIELD = 100 };
struct prompt {
    HWND field;
    int done, saved;
};

static LRESULT CALLBACK handle(HWND window, UINT message, WPARAM wide, LPARAM data) {
    struct prompt *state = (struct prompt *)GetWindowLongPtrW(window, GWLP_USERDATA);
    if (message == WM_ACTIVATE && LOWORD(wide) != WA_INACTIVE && state && state->field) {
        SetFocus(state->field);
        return 0;
    }
    if (state && (message == WM_CLOSE ||
                  (message == WM_COMMAND && (LOWORD(wide) == IDOK || LOWORD(wide) == IDCANCEL)))) {
        state->saved = message == WM_COMMAND && LOWORD(wide) == IDOK;
        state->done = 1;
        return 0;
    }
    return DefWindowProcW(window, message, wide, data);
}

// Returns the UTF-8 length, 0 when cancelled, or -1 on failure.
int arch_prompt_key(const char *destination, char *buffer, size_t capacity) {
    WCHAR target[4096], key[1026];
    struct prompt state = {0};
    HINSTANCE module = GetModuleHandleW(NULL);
    WNDCLASSW type = {0};
    NONCLIENTMETRICSW metrics = {sizeof metrics};
    HWND window, item;
    HFONT font;
    HDC screen;
    MSG message;
    RECT area = {0, 0, 480, 292};
    DWORD style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
    int dpi, length = 0, i;

    if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, destination, -1, target, 4096)) return -1;
    SetProcessDPIAware();
    screen = GetDC(NULL);
    dpi = GetDeviceCaps(screen, LOGPIXELSX);
    ReleaseDC(NULL, screen);
#define PX(n) MulDiv(n, dpi, 96)
    SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, sizeof metrics, &metrics, 0);
    font = CreateFontIndirectW(&metrics.lfMessageFont);

    type.lpfnWndProc = handle;
    type.hInstance = module;
    type.hCursor = LoadCursorW(NULL, (LPCWSTR)IDC_ARROW);
    type.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    type.lpszClassName = L"ArchKeyPrompt";
    RegisterClassW(&type);
    area.right = PX(area.right);
    area.bottom = PX(area.bottom);
    AdjustWindowRectEx(&area, style, FALSE, WS_EX_TOPMOST | WS_EX_DLGMODALFRAME);
    area.right -= area.left;
    area.bottom -= area.top;
    window = CreateWindowExW(WS_EX_TOPMOST | WS_EX_DLGMODALFRAME, type.lpszClassName,
                             L"Arch · 綁定或更新金鑰", style,
                             (GetSystemMetrics(SM_CXSCREEN) - area.right) / 2,
                             (GetSystemMetrics(SM_CYSCREEN) - area.bottom) / 2,
                             area.right, area.bottom, NULL, NULL, module, NULL);
    if (!window) return -1;

    const struct {
        LPCWSTR type, text;
        DWORD style;
        int x, y, width, height, id;
    } parts[] = {
        {L"STATIC", L"請確認下列目標後輸入金鑰。儲存會覆寫這個目標原有的金鑰。", 0, 20, 16, 440, 40, 0},
        // Read-only edit, so a long address wraps and scrolls instead of being cut off.
        {L"EDIT", target, WS_BORDER | WS_VSCROLL | ES_MULTILINE | ES_READONLY, 20, 60, 440, 96, 0},
        {L"STATIC", L"金鑰", 0, 20, 170, 440, 20, 0},
        {L"EDIT", L"", WS_BORDER | WS_TABSTOP | ES_PASSWORD | ES_AUTOHSCROLL, 20, 192, 440, 26, FIELD},
        {L"BUTTON", L"儲存至系統憑證庫", WS_TABSTOP | BS_DEFPUSHBUTTON, 200, 240, 160, 32, IDOK},
        {L"BUTTON", L"取消", WS_TABSTOP, 370, 240, 90, 32, IDCANCEL},
    };
    for (i = 0; i < (int)(sizeof parts / sizeof *parts); i++) {
        item = CreateWindowExW(0, parts[i].type, parts[i].text, WS_CHILD | WS_VISIBLE | parts[i].style,
                               PX(parts[i].x), PX(parts[i].y), PX(parts[i].width), PX(parts[i].height),
                               window, (HMENU)(INT_PTR)parts[i].id, module, NULL);
        if (!item) {
            DestroyWindow(window);
            return -1;
        }
        SendMessageW(item, WM_SETFONT, (WPARAM)font, TRUE);
        if (parts[i].id == FIELD) state.field = item;
    }
    SendMessageW(state.field, EM_SETLIMITTEXT, 1025, 0);
    SetWindowLongPtrW(window, GWLP_USERDATA, (LONG_PTR)&state);
    ShowWindow(window, SW_SHOWNORMAL);
    SetForegroundWindow(window);
    SetFocus(state.field);
    while (!state.done && GetMessageW(&message, NULL, 0, 0) > 0) {
        if (!IsDialogMessageW(window, &message)) {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    if (state.saved) {
        length = -1;
        if (GetWindowTextW(state.field, key, 1026))
            length = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, key, -1, buffer, (int)capacity, NULL, NULL) - 1;
        if (length < 1) length = -1;
        SecureZeroMemory(key, sizeof key);
    }
    SetWindowTextW(state.field, L"");
    DestroyWindow(window);
    DeleteObject(font);
    return length;
}
