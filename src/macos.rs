//! macOS services, called directly: the Keychain and the system alert window.
#![allow(non_upper_case_globals)]

use std::ffi::{CStr, CString, c_char, c_double, c_void};
use std::ptr::{null, null_mut};

use crate::approval::{Approver, Question};
use crate::error::{Error, Result};
use crate::vault::VaultStore;

type CFTypeRef = *const c_void;
type CFIndex = isize;
type OSStatus = i32;

const UTF8: u32 = 0x0800_0100;
const ERR_ITEM_NOT_FOUND: OSStatus = -25300;
const ERR_USER_CANCELED: OSStatus = -128;
const ERR_AUTH_FAILED: OSStatus = -25293;
const ERR_INTERACTION_NOT_ALLOWED: OSStatus = -25308;

/// `kCFUserNotificationCautionAlertLevel`
const CAUTION: usize = 2;
/// `kCFUserNotificationAlternateResponse`: the second button.
const ALTERNATE: usize = 1;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFBooleanTrue: CFTypeRef;

    fn CFRelease(object: CFTypeRef);
    fn CFStringCreateWithBytes(
        allocator: CFTypeRef,
        bytes: *const u8,
        length: CFIndex,
        encoding: u32,
        external: u8,
    ) -> CFTypeRef;
    fn CFDataCreate(allocator: CFTypeRef, bytes: *const u8, length: CFIndex) -> CFTypeRef;
    fn CFDataGetLength(data: CFTypeRef) -> CFIndex;
    fn CFDataGetBytePtr(data: CFTypeRef) -> *const u8;
    fn CFDictionaryCreateMutable(
        allocator: CFTypeRef,
        capacity: CFIndex,
        keys: *const c_void,
        values: *const c_void,
    ) -> *mut c_void;
    fn CFDictionarySetValue(dictionary: *mut c_void, key: CFTypeRef, value: CFTypeRef);
    fn CFStringGetCString(
        string: CFTypeRef,
        buffer: *mut c_char,
        size: CFIndex,
        encoding: u32,
    ) -> u8;
    fn CFUserNotificationDisplayAlert(
        timeout: c_double,
        flags: usize,
        icon: CFTypeRef,
        sound: CFTypeRef,
        localization: CFTypeRef,
        header: CFTypeRef,
        message: CFTypeRef,
        default_button: CFTypeRef,
        alternate_button: CFTypeRef,
        other_button: CFTypeRef,
        response: *mut usize,
    ) -> i32;
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecClass: CFTypeRef;
    static kSecClassGenericPassword: CFTypeRef;
    static kSecAttrService: CFTypeRef;
    static kSecAttrAccount: CFTypeRef;
    static kSecAttrLabel: CFTypeRef;
    static kSecValueData: CFTypeRef;
    static kSecReturnData: CFTypeRef;

    fn SecItemAdd(attributes: CFTypeRef, result: *mut CFTypeRef) -> OSStatus;
    fn SecItemCopyMatching(query: CFTypeRef, result: *mut CFTypeRef) -> OSStatus;
    fn SecItemUpdate(query: CFTypeRef, changes: CFTypeRef) -> OSStatus;
    fn SecItemDelete(query: CFTypeRef) -> OSStatus;
    fn SecCopyErrorMessageString(status: OSStatus, reserved: *mut c_void) -> CFTypeRef;
}

/// An owned CoreFoundation object.
struct Cf(CFTypeRef);

impl Cf {
    fn string(text: &str) -> Self {
        // SAFETY: the pointer and length describe a live UTF-8 buffer, which is copied.
        let string = unsafe {
            CFStringCreateWithBytes(null(), text.as_ptr(), text.len() as CFIndex, UTF8, 0)
        };
        assert!(!string.is_null(), "CoreFoundation rejected valid UTF-8");
        Self(string)
    }

    fn data(bytes: &[u8]) -> Self {
        // SAFETY: the pointer and length describe a live buffer, which is copied.
        let data = unsafe { CFDataCreate(null(), bytes.as_ptr(), bytes.len() as CFIndex) };
        assert!(!data.is_null(), "out of memory");
        Self(data)
    }

    fn dictionary(entries: &[(CFTypeRef, CFTypeRef)]) -> Self {
        // SAFETY: the callbacks are the system's own for CF objects, and every key and
        // value is a live CF object that the dictionary retains.
        unsafe {
            let dictionary = CFDictionaryCreateMutable(
                null(),
                0,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            );
            assert!(!dictionary.is_null(), "out of memory");
            for (key, value) in entries {
                CFDictionarySetValue(dictionary, *key, *value);
            }
            Self(dictionary)
        }
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: created by a "Create" or "Copy" function and released exactly once.
        unsafe { CFRelease(self.0) };
    }
}

/// One generic password in the login Keychain. macOS lets the program that
/// created it read it silently and asks the person before any other may.
pub struct Keychain {
    service: String,
}

impl Keychain {
    pub fn new(service: &str) -> Self {
        Self { service: service.into() }
    }

    /// Calls `run` with a query for this item plus `extra` entries.
    fn with_query<T>(
        &self,
        extra: &[(CFTypeRef, CFTypeRef)],
        run: impl FnOnce(CFTypeRef) -> T,
    ) -> T {
        let (service, account) = (Cf::string(&self.service), Cf::string("default"));
        // SAFETY: reading constants that the Security framework initialises at load time.
        let mut entries = unsafe {
            vec![
                (kSecClass, kSecClassGenericPassword),
                (kSecAttrService, service.0),
                (kSecAttrAccount, account.0),
            ]
        };
        entries.extend_from_slice(extra);
        run(Cf::dictionary(&entries).0)
    }
}

fn check(status: OSStatus) -> Result<()> {
    match status {
        0 => Ok(()),
        ERR_USER_CANCELED | ERR_AUTH_FAILED => {
            Err(Error::denied("access to the Stenogram item in the Keychain was refused"))
        }
        ERR_INTERACTION_NOT_ALLOWED => Err(Error::failed(
            "the Keychain is locked. Unlock this Mac, or run `stenogram status` in its own terminal",
        )),
        _ => Err(Error::failed(format!("Keychain: {} ({status})", describe(status)))),
    }
}

fn describe(status: OSStatus) -> String {
    let mut buffer = [0 as c_char; 512];
    // SAFETY: the string is checked for null and owned by `Cf`; the buffer size is passed
    // along, and the buffer is read only when the system reports success.
    unsafe {
        let message = SecCopyErrorMessageString(status, null_mut());
        if message.is_null() {
            return "unknown error".into();
        }
        let message = Cf(message);
        if CFStringGetCString(message.0, buffer.as_mut_ptr(), buffer.len() as CFIndex, UTF8) == 0 {
            return "unknown error".into();
        }
        CStr::from_ptr(buffer.as_ptr()).to_string_lossy().into_owned()
    }
}

impl VaultStore for Keychain {
    fn load(&self) -> Result<Option<String>> {
        let mut found: CFTypeRef = null();
        // SAFETY: a valid query, and `found` receives an owned object on success.
        let status = self
            .with_query(&[unsafe { (kSecReturnData, kCFBooleanTrue) }], |query| unsafe {
                SecItemCopyMatching(query, &mut found)
            });
        if status == ERR_ITEM_NOT_FOUND {
            return Ok(None);
        }
        check(status)?;
        if found.is_null() {
            return Err(Error::failed("the Stenogram item in the Keychain is damaged"));
        }
        let data = Cf(found);
        // SAFETY: kSecReturnData makes the result a CFData, alive while `data` is.
        let bytes = unsafe {
            match CFDataGetLength(data.0) as usize {
                0 => &[], // the pointer may be null then
                length => std::slice::from_raw_parts(CFDataGetBytePtr(data.0), length),
            }
        };
        String::from_utf8(bytes.to_vec())
            .map(Some)
            .map_err(|_| Error::failed("the Stenogram item in the Keychain is damaged"))
    }

    fn save(&self, content: &str) -> Result<()> {
        let data = Cf::data(content.as_bytes());
        // SAFETY: reading a framework constant.
        let value = unsafe { (kSecValueData, data.0) };
        let changes = Cf::dictionary(&[value]);
        // SAFETY: a valid query and a valid dictionary of changes.
        let status = self.with_query(&[], |query| unsafe { SecItemUpdate(query, changes.0) });
        if status != ERR_ITEM_NOT_FOUND {
            return check(status);
        }
        let label = Cf::string("Stenogram");
        // SAFETY: reading a framework constant.
        let label = unsafe { (kSecAttrLabel, label.0) };
        // SAFETY: valid attributes; the created item is not requested back.
        check(self.with_query(&[value, label], |attributes| unsafe {
            SecItemAdd(attributes, null_mut())
        }))
    }

    fn delete(&self) -> Result<()> {
        // SAFETY: a valid query.
        match self.with_query(&[], |query| unsafe { SecItemDelete(query) }) {
            ERR_ITEM_NOT_FOUND => Ok(()),
            status => check(status),
        }
    }
}

/// The system alert window. It is drawn by macOS, not by the calling terminal,
/// so text printed by another program cannot answer it.
pub struct AlertWindow {
    pub timeout_seconds: f64,
}

impl Approver for AlertWindow {
    fn ask(&self, question: &Question) -> Result<bool> {
        let [title, details, no, yes] =
            [&question.title, &question.details, question.no, question.yes].map(Cf::string);
        let mut response = usize::MAX;
        // SAFETY: all objects are live CFStrings or null where null is allowed, and
        // `response` is a valid place for the answer.
        let status = unsafe {
            CFUserNotificationDisplayAlert(
                self.timeout_seconds,
                CAUTION,
                null(),
                null(),
                null(),
                title.0,
                details.0,
                no.0,
                yes.0,
                null(),
                &mut response,
            )
        };
        if status != 0 {
            return Err(Error::denied(
                "could not show the approval window: nobody is logged in at this Mac's screen",
            ));
        }
        // The low two bits name the button. A timeout counts as "cancel", which is 3.
        Ok(response & 3 == ALTERNATE)
    }
}

/// The macOS version, for the device list in Telegram.
pub fn version() -> Option<String> {
    let mut buffer = [0u8; 32];
    let mut size = buffer.len();
    let name = CString::new("kern.osproductversion").ok()?;
    // SAFETY: `size` holds the buffer's length, and nothing is written past it.
    let status = unsafe {
        libc::sysctlbyname(name.as_ptr(), buffer.as_mut_ptr().cast(), &mut size, null_mut(), 0)
    };
    if status != 0 {
        return None;
    }
    CStr::from_bytes_until_nul(&buffer).ok()?.to_str().ok().map(str::to_owned)
}
