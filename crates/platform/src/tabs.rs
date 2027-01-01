//! The tabs of a browser window, as it shows them to screen readers. What is on a page is never looked at.
use crate::util::hwnd;
use smooth_core::tabs::{clean, Tab};
use std::collections::VecDeque;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;

/// More parts than any browser has around its page.
const MOST: usize = 900;

struct Found {
    e: IUIAutomationElement,
    tab: Tab,
}
fn find(ui: &IUIAutomation, h: isize) -> Result<Vec<Found>> {
    let mut out = vec![];
    unsafe {
        let keep = ui.CreateCacheRequest()?;
        for p in [UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_SelectionItemIsSelectedPropertyId] {
            keep.AddProperty(p)?;
        }
        let any = ui.CreateTrueCondition()?;
        let mut next = VecDeque::from([ui.ElementFromHandle(hwnd(h))?]);
        let mut seen = 0;
        while let Some(e) = next.pop_front() {
            let Ok(all) = e.FindAllBuildCache(TreeScope_Children, &any, &keep) else { continue };
            for i in 0..all.Length()? {
                let Ok(e) = all.GetElement(i) else { continue };
                seen += 1;
                match e.CachedControlType() {
                    // The page itself. It can have tabs of its own, and is none of our business.
                    Ok(t) if t == UIA_DocumentControlTypeId => {}
                    Ok(t) if t == UIA_TabItemControlTypeId => {
                        let name = e.CachedName().map(|n| n.to_string()).unwrap_or_default();
                        let on = e.GetCachedPropertyValue(UIA_SelectionItemIsSelectedPropertyId).ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false);
                        out.push(Found { e, tab: Tab { name: clean(&name), on } });
                    }
                    Ok(_) if seen < MOST => next.push_back(e),
                    _ => {}
                }
            }
        }
    }
    Ok(out)
}
fn automation() -> Result<IUIAutomation> {
    unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
}

/// Empty when the browser says nothing about them.
pub fn read(h: isize) -> Vec<Tab> {
    automation().and_then(|ui| find(&ui, h)).map(|v| v.into_iter().map(|f| f.tab).collect()).unwrap_or_default()
}
/// Go to a tab. It may have moved since it was shown, so its name counts more than its place.
pub fn choose(h: isize, n: usize, name: &str) -> bool {
    let Ok(all) = automation().and_then(|ui| find(&ui, h)) else { return false };
    let Some(f) = all.get(n).filter(|f| f.tab.name == name).or_else(|| all.iter().find(|f| f.tab.name == name)) else { return false };
    let on = |p: &IUIAutomationSelectionItemPattern| unsafe { p.CurrentIsSelected() }.is_ok_and(|b| b.as_bool());
    unsafe {
        let pick = f.e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).ok();
        if let Some(p) = &pick {
            if on(p) {
                return true;
            }
            let _ = p.Select();
            std::thread::sleep(Duration::from_millis(120));
            if on(p) {
                return true;
            }
        }
        // Some only know what a click would do.
        f.e.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId).and_then(|p| p.DoDefaultAction()).is_ok()
            || f.e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).and_then(|p| p.Invoke()).is_ok()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_window_that_is_gone_has_none() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        assert!(super::read(1).is_empty() && !super::choose(1, 0, "x"));
    }
}
