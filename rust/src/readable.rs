//! What screen readers and voice control find in the dock's windows. To them a window with pictures is empty, so each
//! window lists what is in it as `Thing`s, and this file passes the list on through Windows' UI Automation.
//!
//! UI Automation asks from threads of its own. A window's things belong to the thread of that window, so the question is
//! posted to it, and an answer that doesn't come in time counts as "not there".
#![allow(non_upper_case_globals)] // The names in Windows, which `match` would else complain about.
use crate::graphics::Place;
use std::cell::RefCell;
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::Duration;
use windows::core::{implement, Error, IUnknown, Interface, Result, BSTR, HRESULT, PCWSTR, VARIANT};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::Variant::VT_I4;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const ASK: u32 = WM_APP + 30;
/// Uses the thing whose number is in the first parameter, as a click would. For a slider, the second one is the new value.
pub const USE: u32 = WM_APP + 31;
const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq)]
pub enum Role {
    Text,
    Button,
    Switch(bool),
    /// One of several, and whether it is the chosen one.
    Choice(bool),
    /// From 0 to 100.
    Slider(f64),
    /// With what is typed in it.
    Field(String),
    /// A picture that the arrow keys work in.
    Canvas,
}

/// Something in a window that can be read out or used.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    /// Its number in the window.
    pub id: usize,
    pub name: String,
    pub role: Role,
    /// On the screen.
    pub place: RECT,
    pub is_off: bool,
    pub has_focus: bool,
}

impl Thing {
    pub fn new(id: usize, name: impl AsRef<str>, role: Role, place: RECT) -> Self {
        let name = name.as_ref().lines().collect::<Vec<_>>().join(", ");
        Thing { id, name, role, place, is_off: false, has_focus: false }
    }

    pub fn focused(self, has_focus: bool) -> Self {
        Thing { has_focus, ..self }
    }

    pub fn off(self, is_off: bool) -> Self {
        Thing { is_off, ..self }
    }
}

/// Lists what is in a window. None for a window that has nothing to read, or while it is busy.
pub type Read = fn(HWND) -> Option<Vec<Thing>>;

/// Where a place in a window, in pixels from its corner, is on the screen.
pub fn on_screen(window: HWND, place: Place) -> RECT {
    let mut whole = RECT::default();
    let _ = unsafe { GetWindowRect(window, &mut whole) };
    let (left, top) = (whole.left + place.x.round() as i32, whole.top + place.y.round() as i32);
    RECT { left, top, right: left + place.width.round() as i32, bottom: top + place.height.round() as i32 }
}

/// Call this first for each message. Returns the answer if the message was a question of UI Automation.
pub fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM, read: Read) -> Option<LRESULT> {
    if let Some(answer) = hide_picture(window, message, w, l) {
        return Some(answer);
    }
    match message {
        WM_GETOBJECT if l.0 as i32 == UiaRootObjectId => {
            read(window)?;
            let root: IRawElementProviderSimple = Shown { window: window.0 as isize, read }.into();
            Some(unsafe { UiaReturnRawElementProvider(window, w, l, &root) })
        }
        ASK => {
            let asking = take_questions(window.0 as isize);
            if let Some(things) = read(window).filter(|_| !asking.is_empty()) {
                asking.into_iter().for_each(|question| {
                    let _ = question.send(things.clone()); // It may have stopped waiting.
                });
            }
            Some(LRESULT(0))
        }
        _ => None,
    }
}

/// A window that clicks go through only shows the picture for another one, so there is nothing to find in it.
pub fn hide_picture(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if message != WM_GETOBJECT || l.0 as i32 != UiaRootObjectId {
        return None;
    }
    let is_picture = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT.0 != 0;
    is_picture.then(|| {
        let picture: IRawElementProviderSimple = Picture(window.0 as isize).into();
        unsafe { UiaReturnRawElementProvider(window, w, l, &picture) }
    })
}

#[implement(IRawElementProviderSimple)]
struct Picture(isize);

impl IRawElementProviderSimple_Impl for Picture_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        nothing()
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match property {
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => false.into(),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(HWND(self.0 as _)) }
    }
}

type Told = (isize, i32);
thread_local!(static LAST_FOCUS: RefCell<Option<(Told, String, Role)>> = const { RefCell::new(None) });

/// Tells screen readers if the keyboard is on something else now, or if that has changed. Call it after keys and the like.
pub fn follow_focus(window: HWND, read: Read) {
    if !unsafe { UiaClientsAreListening() }.as_bool() {
        return;
    }
    let window = window.0 as isize;
    let focused = read(HWND(window as _)).and_then(|things| things.into_iter().find(|thing| thing.has_focus));
    let now = focused.as_ref().map(|thing| {
        // Letters are read out as they are typed, so they are no news.
        let role = if let Role::Field(_) = thing.role { Role::Field(String::new()) } else { thing.role.clone() };
        ((window, thing.id as i32), thing.name.clone(), role)
    });
    if LAST_FOCUS.with_borrow_mut(|last| std::mem::replace(last, now.clone()) == now) {
        return;
    }
    if let Some(thing) = focused {
        let child: IRawElementProviderSimple = Child { shown: Shown { window, read }, id: thing.id }.into();
        let _ = unsafe { UiaRaiseAutomationEvent(&child, UIA_AutomationFocusChangedEventId) };
    }
}

// Questions from other threads.

type Question = Sender<Vec<Thing>>;
static QUESTIONS: Mutex<Vec<(isize, Question)>> = Mutex::new(vec![]);

fn take_questions(window: isize) -> Vec<Question> {
    let mut all = QUESTIONS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (here, others) = std::mem::take(&mut *all).into_iter().partition(|(asked, _)| *asked == window);
    *all = others;
    here.into_iter().map(|(_, question): (isize, Question)| question).collect()
}

fn gone() -> Error {
    HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32).into()
}

/// What UI Automation takes as "there is none".
fn nothing<T>() -> Result<T> {
    Err(Error::empty())
}

/// A window as UI Automation sees it.
#[derive(Clone)]
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Shown {
    window: isize,
    read: Read,
}

impl Shown {
    fn handle(&self) -> HWND {
        HWND(self.window as _)
    }

    fn things(&self) -> Result<Vec<Thing>> {
        if unsafe { GetWindowThreadProcessId(self.handle(), None) == GetCurrentThreadId() } {
            return (self.read)(self.handle()).ok_or_else(gone);
        }
        let (tell, told) = channel();
        QUESTIONS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((self.window, tell));
        if unsafe { PostMessageW(self.handle(), ASK, None, None) }.is_err() {
            take_questions(self.window);
            return Err(gone());
        }
        told.recv_timeout(PATIENCE).map_err(|_| gone())
    }

    fn child(&self, thing: Option<&Thing>) -> Result<IRawElementProviderFragment> {
        thing.map_or_else(nothing, |thing| Ok(Child { shown: self.clone(), id: thing.id }.into()))
    }
}

impl IRawElementProviderSimple_Impl for Shown_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        nothing()
    }

    fn GetPropertyValue(&self, _: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(VARIANT::default()) // Windows knows the window's name and place.
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(self.handle()) }
    }
}

impl IRawElementProviderFragment_Impl for Shown_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let things = match direction {
            NavigateDirection_FirstChild | NavigateDirection_LastChild => self.things()?,
            _ => return nothing(),
        };
        self.child(if direction == NavigateDirection_FirstChild { things.first() } else { things.last() })
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut()) // It has the one of its window.
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let mut place = RECT::default();
        unsafe { GetWindowRect(self.handle(), &mut place) }?;
        Ok(told_place(place))
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Shown::clone(self).into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Shown_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let is_in = |place: RECT| {
            (place.left as f64..place.right as f64).contains(&x) && (place.top as f64..place.bottom as f64).contains(&y)
        };
        let things = self.things()?;
        // Buttons are listed after the larger things that they lie on.
        match things.iter().rev().find(|thing| is_in(thing.place)) {
            None => Ok(Shown::clone(self).into()),
            thing => self.child(thing),
        }
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        self.child(self.things()?.iter().find(|thing| thing.has_focus))
    }
}

/// One of the things in a window.
#[derive(Clone)]
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IInvokeProvider,
    IToggleProvider,
    ISelectionItemProvider,
    IRangeValueProvider,
    IValueProvider
)]
struct Child {
    shown: Shown,
    id: usize,
}

impl Child {
    fn thing(&self) -> Result<Thing> {
        self.shown.things()?.into_iter().find(|thing| thing.id == self.id).ok_or_else(gone)
    }

    /// Posted, because using it can open a menu, which only returns when it closes.
    fn use_it(&self, value: isize) -> Result<()> {
        if self.thing()?.is_off {
            return Err(HRESULT(UIA_E_ELEMENTNOTENABLED as i32).into());
        }
        unsafe { PostMessageW(self.shown.handle(), USE, WPARAM(self.id), LPARAM(value)) }
    }
}

fn told_place(place: RECT) -> UiaRect {
    UiaRect {
        left: place.left as f64,
        top: place.top as f64,
        width: (place.right - place.left) as f64,
        height: (place.bottom - place.top) as f64,
    }
}

impl IRawElementProviderSimple_Impl for Child_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let child = Child::clone(self);
        match (pattern, self.thing()?.role) {
            (UIA_InvokePatternId, Role::Button | Role::Choice(_) | Role::Field(_) | Role::Canvas) => {
                IInvokeProvider::from(child).cast()
            }
            (UIA_TogglePatternId, Role::Switch(_)) => IToggleProvider::from(child).cast(),
            (UIA_SelectionItemPatternId, Role::Choice(_)) => ISelectionItemProvider::from(child).cast(),
            (UIA_RangeValuePatternId, Role::Slider(_)) => IRangeValueProvider::from(child).cast(),
            (UIA_ValuePatternId, Role::Field(_)) => IValueProvider::from(child).cast(),
            _ => nothing(),
        }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let thing = self.thing()?;
        Ok(match property {
            UIA_NamePropertyId => BSTR::from(thing.name.as_str()).into(),
            UIA_ControlTypePropertyId => match thing.role {
                Role::Text => UIA_TextControlTypeId,
                Role::Button => UIA_ButtonControlTypeId,
                Role::Switch(_) => UIA_CheckBoxControlTypeId,
                Role::Choice(_) => UIA_RadioButtonControlTypeId,
                Role::Slider(_) => UIA_SliderControlTypeId,
                Role::Field(_) => UIA_EditControlTypeId,
                Role::Canvas => UIA_CustomControlTypeId,
            }
            .0
            .into(),
            UIA_IsEnabledPropertyId => (!thing.is_off).into(),
            UIA_HasKeyboardFocusPropertyId => thing.has_focus.into(),
            UIA_IsKeyboardFocusablePropertyId => (thing.role != Role::Text).into(),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => true.into(),
            UIA_IsOffscreenPropertyId => (thing.place.right <= thing.place.left).into(),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}

impl IRawElementProviderFragment_Impl for Child_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let by = match direction {
            NavigateDirection_Parent => return Ok(self.shown.clone().into()),
            NavigateDirection_NextSibling => 1,
            NavigateDirection_PreviousSibling => -1,
            _ => return nothing(),
        };
        let things = self.shown.things()?;
        let at = things.iter().position(|thing| thing.id == self.id).ok_or_else(gone)?;
        self.shown.child(at.checked_add_signed(by).and_then(|i| things.get(i)))
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            let id = SafeArrayCreateVector(VT_I4, 0, 2);
            if id.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            for (i, part) in [UiaAppendRuntimeId as i32, self.id as i32].iter().enumerate() {
                SafeArrayPutElement(id, &(i as i32), part as *const i32 as _)?;
            }
            Ok(id)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(told_place(self.thing()?.place))
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(()) // The keyboard goes through the things in order.
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.shown.clone().into())
    }
}

impl IInvokeProvider_Impl for Child_Impl {
    fn Invoke(&self) -> Result<()> {
        self.use_it(0)
    }
}

impl IToggleProvider_Impl for Child_Impl {
    fn Toggle(&self) -> Result<()> {
        self.use_it(0)
    }

    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(if self.thing()?.role == Role::Switch(true) { ToggleState_On } else { ToggleState_Off })
    }
}

impl ISelectionItemProvider_Impl for Child_Impl {
    fn Select(&self) -> Result<()> {
        self.use_it(0)
    }

    fn AddToSelection(&self) -> Result<()> {
        self.use_it(0)
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into()) // One of them is always chosen.
    }

    fn IsSelected(&self) -> Result<BOOL> {
        Ok((self.thing()?.role == Role::Choice(true)).into())
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}

impl IRangeValueProvider_Impl for Child_Impl {
    fn SetValue(&self, value: f64) -> Result<()> {
        if !(0.0..=100.0).contains(&value) {
            return Err(E_INVALIDARG.into());
        }
        self.use_it(value.round() as isize)
    }

    fn Value(&self) -> Result<f64> {
        match self.thing()?.role {
            Role::Slider(value) => Ok(value),
            _ => Err(gone()),
        }
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(self.thing()?.is_off.into())
    }

    fn Maximum(&self) -> Result<f64> {
        Ok(100.0)
    }

    fn Minimum(&self) -> Result<f64> {
        Ok(0.0)
    }

    fn LargeChange(&self) -> Result<f64> {
        Ok(10.0)
    }

    fn SmallChange(&self) -> Result<f64> {
        Ok(2.0)
    }
}

impl IValueProvider_Impl for Child_Impl {
    fn SetValue(&self, _: &PCWSTR) -> Result<()> {
        Err(E_NOTIMPL.into()) // It is typed.
    }

    fn Value(&self) -> Result<BSTR> {
        match self.thing()?.role {
            Role::Field(text) => Ok(text.as_str().into()),
            _ => Err(gone()),
        }
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}
