#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#include <stdbool.h>

static bool (*requestQuit)(void);

static NSApplicationTerminateReply shouldTerminate(id self, SEL cmd, NSApplication *app) {
    // OGB issues a fresh terminate: once the window has actually closed.
    return requestQuit() ? NSTerminateCancel : NSTerminateNow;
}

bool ogb_intercept_quit(bool (*request)(void)) {
    id<NSApplicationDelegate> delegate = NSApp.delegate;
    SEL selector = @selector(applicationShouldTerminate:);
    struct objc_method_description method = protocol_getMethodDescription(
        @protocol(NSApplicationDelegate),
        selector,
        NO,
        YES
    );
    // GPUI supplies applicationWillTerminate: but no veto hook. Never
    // replace its own implementation if a future backend adds one.
    if (!delegate || !method.types || [delegate respondsToSelector:selector]) {
        return false;
    }
    requestQuit = request;
    if (!class_addMethod(object_getClass(delegate), selector, (IMP)shouldTerminate, method.types)) {
        return false;
    }
    // Refresh AppKit's cached optional delegate methods.
    NSApp.delegate = nil;
    NSApp.delegate = delegate;
    return true;
}
