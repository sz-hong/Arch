#import <AppKit/AppKit.h>

// Runs only in the short-lived arch-core helper, outside Studio's WebView.
int arch_prompt_key(const char *destination, char *buffer, size_t capacity) {
    @autoreleasepool {
        NSApplication *app = NSApplication.sharedApplication;
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [app finishLaunching];
        NSMenu *menu = [NSMenu new];
        NSMenuItem *edit = [menu addItemWithTitle:@"編輯" action:nil keyEquivalent:@""];
        edit.submenu = [[NSMenu alloc] initWithTitle:@"編輯"];
        [edit.submenu addItemWithTitle:@"貼上" action:@selector(paste:) keyEquivalent:@"v"];
        [edit.submenu addItemWithTitle:@"全選" action:@selector(selectAll:) keyEquivalent:@"a"];
        app.mainMenu = menu;
        NSAlert *alert = [NSAlert new];
        alert.messageText = @"Arch · 綁定或更新 API Key";
        alert.informativeText = [NSString stringWithFormat:
            @"請確認模型及完整網址。儲存將覆寫這個設定的鑰匙圈項目。\n\n%s", destination];
        NSSecureTextField *field = [[NSSecureTextField alloc] initWithFrame:NSMakeRect(0, 0, 420, 28)];
        field.placeholderString = @"API Key";
        alert.accessoryView = field;
        [alert addButtonWithTitle:@"儲存至鑰匙圈"];
        [alert addButtonWithTitle:@"取消"].keyEquivalent = @"\033";
        alert.window.initialFirstResponder = field;
        [app activateIgnoringOtherApps:YES];
        if ([alert runModal] != NSAlertFirstButtonReturn) return 0;
        NSString *value = field.stringValue;
        NSUInteger length = [value lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
        if (!length || length >= capacity ||
            ![value getCString:buffer maxLength:capacity encoding:NSUTF8StringEncoding]) return -1;
        return (int)length;
    }
}
