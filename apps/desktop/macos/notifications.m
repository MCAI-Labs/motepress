#import <UserNotifications/UserNotifications.h>
#import <stdatomic.h>

// Called only by the bundled foreground application. Never send article contents.
static atomic_int permission;
int mp_notification(int command) {
    if (![[NSBundle mainBundle].bundleIdentifier isEqualToString:@"org.mcai-labs.motepress.desktop"]) return -1;
    if (command == 0) return atomic_load(&permission);
    UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
    if (command == 1) {
        [center requestAuthorizationWithOptions:UNAuthorizationOptionAlert completionHandler:^(BOOL granted, NSError *error) {
            atomic_store(&permission, granted && !error ? 1 : -1);
        }];
    } else if (command == 2) {
        [center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *settings) {
            atomic_store(&permission, settings.authorizationStatus == UNAuthorizationStatusAuthorized ? 1 : -1);
        }];
    } else if (command == 3) {
        UNMutableNotificationContent *body = [UNMutableNotificationContent new];
        body.title = @"MotePress 工作区异常";
        body.body = @"请打开工作台查看需要复核的项目。";
        UNNotificationRequest *request = [UNNotificationRequest requestWithIdentifier:@"workspace-health" content:body trigger:nil];
        [center addNotificationRequest:request withCompletionHandler:^(NSError *error) {
            if (error) atomic_store(&permission, -1);
        }];
    }
    return atomic_load(&permission);
}
