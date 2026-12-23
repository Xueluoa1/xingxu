use super::{
    event_loop::smoke_result,
    island::island_drop,
    panes::{browser_args, native_bar_available},
    system::update_pause,
};
use crate::native::{self, Display};
use serde_json::{json, Value};
use std::{collections::HashMap, time::Duration};

#[test]
fn missing_taskbar_finishes_smoke_immediately_and_keeps_normal_retry_silent() {
    for r in [native::rect(0,0,0,0), native::rect(1,1,0,40), native::rect(0,0,80,0)] {
        let mut errors = vec![];
        assert!(!native_bar_available(&r, false, &mut errors));
        assert!(errors.is_empty());
        assert!(!native_bar_available(&r, true, &mut errors));
        let result = smoke_result(&HashMap::new(), &errors, false, Duration::ZERO).unwrap();
        assert_eq!(result["ok"], false);
        assert!(result["errors"][0].as_str().unwrap().contains("任务栏"));
        assert_eq!(result.get("bar"), Some(&Value::Null));
        assert_eq!(result.get("island"), Some(&Value::Null));
    }
}

#[test]
fn smoke_timeout_keeps_partial_results_and_names_missing_windows() {
    let mut reports = HashMap::new();
    for role in ["cc", "desk", "deskTop", "other", "extra"] {
        reports.insert(role.to_owned(), json!({"role":role}));
    }
    assert!(smoke_result(&reports, &[], true, Duration::from_secs(34)).is_none());
    for role in ["island", "bar"] {
        let result = smoke_result(&reports, &[], true, Duration::from_secs(35)).unwrap();
        assert_eq!(result["ok"], false);
        assert_eq!(result.get(role), Some(&Value::Null));
        assert!(result["errors"][0].as_str().unwrap().contains(role));
        assert_eq!(result["windows"]["cc"]["role"], "cc");
        reports.insert(role.into(), json!({"renderer":"native"}));
    }
    let result = smoke_result(&reports, &[], true, Duration::ZERO).unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["bar"]["renderer"], "native");
    assert_eq!(result["island"]["renderer"], "native");
}

#[test]
fn webview_gpu_policy_preserves_liquid_and_fallback() {
    let software = |v: &Value, native| browser_args(v, native).split_whitespace().any(|s| s=="--disable-gpu");
    let classic = json!({"preset":"classic","widgets":[{"s":{"preset":null}}]});
    assert!(software(&classic, true));
    assert!(!software(&classic, false));
    for path in ["/preset", "/island/preset", "/widgets/0/s/preset"] {
        let mut v = classic.clone();
        v["island"] = json!({"preset":null});
        *v.pointer_mut(path).unwrap() = json!("liquid");
        assert!(!software(&v, true));
    }
}
#[test]
fn native_drop_uses_destination_physical_bounds() {
    let screen=|id:&str,bounds,scale,hz|Display{id:id.into(),name:id.into(),bounds,work:bounds,scale,hz};
    let ds=[
        screen("primary",native::rect(0,0,1920,1080),1.25,165),
        screen("left",native::rect(-2560,-180,2560,1440),1.,75),
    ];
    assert_eq!(island_drop(&ds,"primary",(-1,553),true),Some(("left".into(),0)));
    assert_eq!(island_drop(&ds,"primary",(-1,180),true),Some(("left".into(),-25)));
    assert_eq!(island_drop(&ds,"primary",(-1280,-160),false),Some(("left".into(),0)));
    assert_eq!(island_drop(&ds,"primary",(-1,42),false),Some(("left".into(),45)));
    assert_eq!(island_drop(&ds,"left",(480,5),false),Some(("primary".into(),-25)));
    assert_eq!(island_drop(&ds,"primary",(0,0),false),None);
    assert_eq!(island_drop(&ds,"left",(0,-1),false),None);
}
#[test]
fn lock_and_suspend_have_independent_lifetimes() {
    let mut reasons = 0;
    for (cause, active, transition) in [
        (native::LOCKED, true, Some(true)),
        (native::SUSPENDED, true, None),
        (native::SUSPENDED, false, None),
        (native::LOCKED, false, Some(false)),
        (native::LOCKED, false, None),
    ] {
        assert_eq!(update_pause(&mut reasons, cause, active), transition);
    }
}
