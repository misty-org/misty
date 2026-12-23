#import <Foundation/Foundation.h>
#import <UIKit/UIKit.h>
#import <objc/runtime.h>

static NSMutableSet<NSString *> *MistySwizzledDelegateClassNames(void) {
    static NSMutableSet<NSString *> *set = nil;
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        set = [NSMutableSet set];
    });
    return set;
}

static void MistyForwardDeviceToken(NSData *deviceToken) {
    if (deviceToken == nil) {
        return;
    }
    Class bridgeClass = NSClassFromString(@"MistyPushBridge");
    SEL forwardSel = NSSelectorFromString(@"forwardDeviceToken:");
    if (bridgeClass != Nil && [bridgeClass respondsToSelector:forwardSel]) {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Warc-performSelector-leaks"
        [bridgeClass performSelector:forwardSel withObject:deviceToken];
#pragma clang diagnostic pop
    }
}

static void MistyInstallRemoteRegistrationHook(Class delegateClass) {
    if (delegateClass == Nil) {
        return;
    }
    NSString *className = NSStringFromClass(delegateClass);
    if (className == nil) {
        return;
    }
    NSMutableSet<NSString *> *swizzled = MistySwizzledDelegateClassNames();
    @synchronized(swizzled) {
        if ([swizzled containsObject:className]) {
            return;
        }
        [swizzled addObject:className];

        SEL selector = @selector(application:didRegisterForRemoteNotificationsWithDeviceToken:);
        Method existingMethod = class_getInstanceMethod(delegateClass, selector);
        IMP previousImp = existingMethod != NULL ? method_getImplementation(existingMethod) : NULL;
        const char *types = existingMethod != NULL ? method_getTypeEncoding(existingMethod) : "v@:@@";

        typedef void (*DidRegisterFn)(id, SEL, UIApplication *, NSData *);
        id block = ^(id selfObj, UIApplication *application, NSData *deviceToken) {
            MistyForwardDeviceToken(deviceToken);
            if (previousImp != NULL) {
                ((DidRegisterFn)previousImp)(selfObj, selector, application, deviceToken);
            }
        };
        IMP replacementImp = imp_implementationWithBlock(block);
        if (existingMethod != NULL) {
            method_setImplementation(existingMethod, replacementImp);
        } else {
            class_addMethod(delegateClass, selector, replacementImp, types);
        }
    }
}

/// Defers MistyPushBridge setup until UIApplicationDidFinishLaunchingNotification so
/// neither Swift runtime initialization nor UNUserNotificationCenter runs inside dyld +load.
@interface MistyBridgeBootstrap : NSObject
@end

@implementation MistyBridgeBootstrap

+ (void)load {
    [[NSNotificationCenter defaultCenter]
        addObserverForName:UIApplicationDidFinishLaunchingNotification
                    object:nil
                     queue:[NSOperationQueue mainQueue]
                usingBlock:^(__unused NSNotification *note) {
                    id<UIApplicationDelegate> delegate = [UIApplication sharedApplication].delegate;
                    if (delegate != nil) {
                        MistyInstallRemoteRegistrationHook([delegate class]);
                    }
                    Class bridgeClass = NSClassFromString(@"MistyPushBridge");
                    SEL installSel = NSSelectorFromString(@"install");
                    if (bridgeClass != Nil && [bridgeClass respondsToSelector:installSel]) {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Warc-performSelector-leaks"
                        [bridgeClass performSelector:installSel];
#pragma clang diagnostic pop
                    }
                }];
}

@end
