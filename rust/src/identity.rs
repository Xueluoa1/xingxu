//! Activate only the registered local installation. A portable copy or a test
//! profile must never open a different copy of the app or change its permissions.
use std::path::Path;
use windows::{
    core::{w, HSTRING},
    ApplicationModel::Package,
    Management::Deployment::PackageManager,
    Win32::{
        System::{Com::{CoCreateInstance, CLSCTX_ALL}, WinRT::{RoInitialize, RoUninitialize, RO_INIT_SINGLETHREADED}},
        UI::Shell::{ApplicationActivationManager, IApplicationActivationManager, AO_NONE},
    },
};

const FAMILY: &str = "XingXu.Rust_0y0md3frq4yrj";

// Only the Control Center needs a Win32 taskbar button. A sparse package
// without a PRI has no unplated target-size resources. Keep the process
// identity for notifications and let this one window use the EXE's icon.
pub fn taskbar_button(raw: windows_sys::Win32::Foundation::HWND) {
    use windows::Win32::{
        Foundation::HWND,
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_AppUserModel_RelaunchCommand,
            PKEY_AppUserModel_RelaunchDisplayNameResource, PKEY_AppUserModel_RelaunchIconResource},
        System::{Com::StructuredStorage::{PropVariantChangeType, PROPVARIANT, PVCHF_DEFAULT}, Variant::VT_LPWSTR},
        UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
    };
    if !Package::Current().and_then(|p| p.Id()).and_then(|id| id.FamilyName())
        .is_ok_and(|f| f.to_string_lossy() == FAMILY) { return; }
    let Ok(path) = std::env::current_exe() else { return };
    let Some(exe) = path.to_str() else { return };
    unsafe {
        let Ok(store) = SHGetPropertyStoreForWindow::<IPropertyStore>(HWND(raw)) else { return };
        // Apply the window ID last, after its launch properties are complete.
        for (key, text) in [
            (PKEY_AppUserModel_RelaunchCommand, format!("\"{exe}\"")),
            (PKEY_AppUserModel_RelaunchIconResource, format!("{exe},-1")),
            (PKEY_AppUserModel_RelaunchDisplayNameResource, "星叙".to_owned()),
            (PKEY_AppUserModel_ID, "XingXu.Rust.ControlCenter".to_owned()),
        ] {
            let mut value = PROPVARIANT::default();
            if PropVariantChangeType(&mut value, &PROPVARIANT::from(text.as_str()), PVCHF_DEFAULT, VT_LPWSTR)
                .and_then(|_| store.SetValue(&key, &value)).is_err() { break; }
        }
    }
}

fn registered_copy() -> Option<()> {
    let exe = std::env::current_exe().ok()?;
    if exe.file_name()? != "星叙.exe" { return None; }
    if Package::Current().and_then(|p| p.Id()).and_then(|id| id.Name())
        .is_ok_and(|name| name.to_string_lossy().eq_ignore_ascii_case("XingXu.Rust")) {
        return None;
    }
    let packages = PackageManager::new().ok()?
        .FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(FAMILY)).ok()?;
    let it = packages.First().ok()?;
    let current = exe.canonicalize().ok()?;
    while it.HasCurrent().ok()? {
        let package = it.Current().ok()?;
        if let Ok(root) = package.EffectiveExternalPath() {
            if !root.is_empty() && Path::new(&root.to_os_string()).join("星叙.exe")
                .canonicalize().is_ok_and(|p| p == current) { return Some(()); }
        }
        if !it.MoveNext().ok()? { break; }
    }
    None
}

pub fn activate_registered_copy(hidden: bool) -> bool {
    struct Apartment;
    impl Drop for Apartment { fn drop(&mut self) { unsafe { RoUninitialize() } } }
    if unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }.is_err() { return false; }
    let _apartment = Apartment;
    if registered_copy().is_none() { return false; }
    // Windows 11 22H2 rejects the local unsigned publisher OID in a Win32
    // side-by-side manifest. Ask the shell to activate the registered AUMID.
    // The marker prevents recursion even if Windows fails to attach identity.
    let args = if hidden { w!("--identity-activated --hidden") } else { w!("--identity-activated") };
    unsafe {
        let manager: windows::core::Result<IApplicationActivationManager> =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_ALL);
        manager.and_then(|m| m.ActivateApplication(w!("XingXu.Rust_0y0md3frq4yrj!XingXu"), args, AO_NONE))
            .is_ok_and(|pid| pid != 0)
    }
}
