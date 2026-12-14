//! macOS notifications: a webhook arrived while its window wasn't in front.
//! Only from `Yuki.app`: `UNUserNotificationCenter` needs a bundle, and an
//! unbundled process (`cargo run`) crashes asking for it.

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest,
    UNUserNotificationCenter,
};

fn center() -> Option<objc2::rc::Retained<UNUserNotificationCenter>> {
    crate::update::bundle()?;
    Some(UNUserNotificationCenter::currentNotificationCenter())
}

/// Asks once (macOS remembers the answer); call before the first `post`.
pub fn ask() {
    if let Some(center) = center() {
        let done = RcBlock::new(|_: Bool, _: *mut NSError| {});
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &done,
        );
    }
}

/// One at a time: a new one replaces the last instead of piling up.
pub fn post(title: &str, body: &str) {
    let Some(center) = center() else {
        return;
    };
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str("yuki-inbox"),
        &content,
        None,
    );
    center.addNotificationRequest_withCompletionHandler(&request, None);
}
