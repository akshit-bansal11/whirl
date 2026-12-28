//! What a screen reader is told: a window named "Whirl", and a notification each time the
//! highlight, the set or a note changes.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    IRawElementProviderSimple, IRawElementProviderSimple_Impl, NotificationKind_Other,
    NotificationProcessing_MostRecent, ProviderOptions, ProviderOptions_ServerSideProvider,
    ProviderOptions_UseComThreading, UIA_ControlTypePropertyId, UIA_MenuControlTypeId,
    UIA_NamePropertyId, UIA_PATTERN_ID, UIA_PROPERTY_ID, UiaClientsAreListening,
    UiaHostProviderFromHwnd, UiaRaiseNotificationEvent, UiaReturnRawElementProvider,
    UiaRootObjectId,
};
use windows::core::{BSTR, Error, IUnknown, Result, implement};

#[implement(IRawElementProviderSimple)]
struct Provider {
    hwnd: isize,
}

impl IRawElementProviderSimple_Impl for Provider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions(
            ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0,
        ))
    }

    fn GetPatternProvider(&self, _patternid: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(Error::empty())
    }

    fn GetPropertyValue(&self, propertyid: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match propertyid {
            id if id == UIA_NamePropertyId => VARIANT::from("Whirl"),
            id if id == UIA_ControlTypePropertyId => VARIANT::from(UIA_MenuControlTypeId.0),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        // SAFETY: plain call with our own window.
        unsafe { UiaHostProviderFromHwnd(HWND(self.hwnd as *mut c_void)) }
    }
}

/// Answers `WM_GETOBJECT`. `None` for a request that is not for UI Automation.
pub fn object(hwnd: isize, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if lparam.0 as i32 != UiaRootObjectId {
        return None;
    }
    let provider: IRawElementProviderSimple = Provider { hwnd }.into();
    // SAFETY: the arguments are the ones the message arrived with.
    Some(unsafe {
        UiaReturnRawElementProvider(HWND(hwnd as *mut c_void), wparam, lparam, &provider)
    })
}

/// Says `text`, if anything is listening.
pub fn announce(hwnd: isize, text: &str) {
    // SAFETY: only reads whether a client is there.
    if !unsafe { UiaClientsAreListening() }.as_bool() {
        return;
    }
    let provider: IRawElementProviderSimple = Provider { hwnd }.into();
    // SAFETY: the strings outlive the call.
    let raised = unsafe {
        UiaRaiseNotificationEvent(
            &provider,
            NotificationKind_Other,
            NotificationProcessing_MostRecent,
            &BSTR::from(text),
            &BSTR::from("whirl"),
        )
    };
    if let Err(e) = raised {
        tracing::warn!("announcement failed: {e}");
    }
}
