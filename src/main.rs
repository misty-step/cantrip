#![allow(warnings)]
use std::{ffi::{c_char,c_void},ptr,thread,time::{Instant,Duration}};
use objc2::rc::{Retained,autoreleasepool}; use objc2::runtime::ProtocolObject;
use objc2_app_kit::*; use objc2_foundation::*;
type Result<T>=std::result::Result<T,String>;
macro_rules! eyre{($($t:tt)*)=>{format!($($t)*)}}
mod tracing{ macro_rules! debug{($($t:tt)*)=>{}} macro_rules! warn_{($($t:tt)*)=>{}} pub(crate) use debug; pub(crate) use warn_ as warn; }
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClipboardSnapshot {
    pub items: Vec<Vec<ClipboardFlavor>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClipboardFlavor {
    pub data_type: String,
    pub data: Vec<u8>,
    pub flags: u32,
}

type PasteboardRef = *const c_void;
type PasteboardItemId = *mut c_void;
type CfTypeRef = *const c_void;
type CfStringRef = *const c_void;
type CfArrayRef = *const c_void;
type CfDataRef = *const c_void;

const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const BAD_PASTEBOARD_FLAVOR: i32 = -25133;
const DUPLICATE_PASTEBOARD_FLAVOR: i32 = -25134;
// Microsoft's Windows App (formerly Microsoft Remote Desktop) reads Hex's
// synthetic ⌘V as a bare "v" (#1048), so Hex types its dictation instead,
// one paced key at a time.
const REMOTE_DESKTOP_CLIENTS: &[&str] = &["com.microsoft.rdc.macos", "com.microsoft.windowsapp"];
// Omnissa Horizon deployments often disable clipboard redirection, so a paste
// inserts nothing (#3601). With Labs › Type into Omnissa Horizon on, Hex types
// into its client the same paced way.
const HORIZON_CLIENT: &str = "com.omnissa.horizon.client.mac";
const SYSTEM_TRANSLATED_FLAVOR: u32 = 1 << 8;
/// `kPasteboardFlavorPromised`: the owner provides the data only when asked.
const PROMISED_FLAVOR: u32 = 1 << 9;
/// File promises: asking for one makes the source app write the file, and a
/// restored copy can't be fulfilled, since Hex then owns the clipboard.
const FILE_PROMISE_FLAVORS: &[&str] = &[
    "com.apple.pasteboard.promised-file-url",
    "com.apple.pasteboard.promised-file-content-type",
    "com.apple.pasteboard.promised-suggested-file-name",
    "com.apple.NSFilePromiseItemMetaData",
];

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn PasteboardCreate(name: CfStringRef, pasteboard: *mut PasteboardRef) -> i32;
    fn PasteboardSynchronize(pasteboard: PasteboardRef) -> u32;
    fn PasteboardClear(pasteboard: PasteboardRef) -> i32;
    fn PasteboardGetItemCount(pasteboard: PasteboardRef, count: *mut usize) -> i32;
    fn PasteboardGetItemIdentifier(
        pasteboard: PasteboardRef,
        index: isize,
        item: *mut PasteboardItemId,
    ) -> i32;
    fn PasteboardCopyItemFlavors(
        pasteboard: PasteboardRef,
        item: PasteboardItemId,
        flavors: *mut CfArrayRef,
    ) -> i32;
    fn PasteboardGetItemFlavorFlags(
        pasteboard: PasteboardRef,
        item: PasteboardItemId,
        flavor: CfStringRef,
        flags: *mut u32,
    ) -> i32;
    fn PasteboardCopyItemFlavorData(
        pasteboard: PasteboardRef,
        item: PasteboardItemId,
        flavor: CfStringRef,
        data: *mut CfDataRef,
    ) -> i32;
    fn PasteboardPutItemFlavor(
        pasteboard: PasteboardRef,
        item: PasteboardItemId,
        flavor: CfStringRef,
        data: CfDataRef,
        flags: u32,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFArrayGetCount(array: CfArrayRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CfArrayRef, index: isize) -> *const c_void;
    fn CFDataCreate(allocator: *const c_void, bytes: *const u8, length: isize) -> CfDataRef;
    fn CFDataGetBytePtr(data: CfDataRef) -> *const u8;
    fn CFDataGetLength(data: CfDataRef) -> isize;
    fn CFStringGetLength(value: CfStringRef) -> isize;
    fn CFStringGetMaximumSizeForEncoding(length: isize, encoding: u32) -> isize;
    fn CFStringGetCString(
        value: CfStringRef,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> bool;
    fn CFStringCreateWithBytes(
        allocator: *const c_void,
        bytes: *const u8,
        length: isize,
        encoding: u32,
        is_external_representation: u8,
    ) -> CfStringRef;
    fn CFRelease(value: CfTypeRef);
}

struct PasteboardHandle(PasteboardRef);

impl Drop for PasteboardHandle {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

pub fn capture_clipboard(clipboard: &NSPasteboard) -> Result<ClipboardSnapshot> {
    let capture_started = Instant::now();
    let pasteboard = create_pasteboard(&clipboard.name())?;
    unsafe { PasteboardSynchronize(pasteboard.0) };
    let mut item_count = 0;
    check_status(
        unsafe { PasteboardGetItemCount(pasteboard.0, &mut item_count) },
        "count clipboard items",
    )?;
    let mut items = Vec::with_capacity(item_count);
    let mut promised = 0_usize;
    for index in 1..=item_count {
        let mut item = ptr::null_mut();
        check_status(
            unsafe { PasteboardGetItemIdentifier(pasteboard.0, index as isize, &mut item) },
            "identify a clipboard item",
        )?;
        let mut flavors = ptr::null();
        check_status(
            unsafe { PasteboardCopyItemFlavors(pasteboard.0, item, &mut flavors) },
            "list clipboard formats",
        )?;
        if flavors.is_null() {
            return Err(eyre!("could not list clipboard formats"));
        }
        let flavor_count = unsafe { CFArrayGetCount(flavors) };
        let result = (0..flavor_count)
            .map(|flavor_index| {
                let flavor = unsafe { CFArrayGetValueAtIndex(flavors, flavor_index) };
                if flavor.is_null() {
                    return Err(eyre!("clipboard format was unavailable"));
                }
                let mut flags = 0;
                check_status(
                    unsafe { PasteboardGetItemFlavorFlags(pasteboard.0, item, flavor, &mut flags) },
                    "inspect clipboard format",
                )?;
                Ok((flavor, flags))
            })
            .collect::<Result<Vec<_>>>()
            .and_then(|flavor_entries| {
                let has_authoritative_flavor = flavor_entries
                    .iter()
                    .any(|&(_, flags)| flags & SYSTEM_TRANSLATED_FLAVOR == 0);
                flavor_entries
                    .into_iter()
                    .map(|(flavor, flags)| {
                        let data_type = cf_string(flavor)?;
                        if !should_preserve_flavor(flags, has_authoritative_flavor) {
                            tracing::debug!(%data_type, "skipping synthesized clipboard format");
                            return Ok(None);
                        }
                        if is_unfulfilled_file_promise(flags, &data_type) {
                            tracing::debug!(%data_type, "skipping an unfulfilled file promise");
                            return Ok(None);
                        }
                        if flags & PROMISED_FLAVOR != 0 {
                            promised += 1;
                        }
                        let mut data = ptr::null();
                        let flavor_started = Instant::now();
                        let status = unsafe {
                            PasteboardCopyItemFlavorData(pasteboard.0, item, flavor, &mut data)
                        };
                        let flavor_ms = flavor_started.elapsed().as_millis();
                        if flavor_ms >= 100 {
                            tracing::warn!(
                                %data_type,
                                flavor_ms,
                                "clipboard format was slow to materialize"
                            );
                        }
                        if status == BAD_PASTEBOARD_FLAVOR {
                            tracing::debug!(%data_type, "skipping unavailable clipboard format");
                            return Ok(None);
                        }
                        check_status(status, "preserve clipboard format")?;
                        if data.is_null() {
                            return Err(eyre!("clipboard format data was unavailable"));
                        }
                        let bytes = cf_data(data);
                        unsafe { CFRelease(data) };
                        Ok(Some(ClipboardFlavor {
                            data_type,
                            data: bytes?,
                            flags: flags & 0x0f,
                        }))
                    })
                    .collect::<Result<Vec<_>>>()
            });
        unsafe { CFRelease(flavors) };
        items.push(result?.into_iter().flatten().collect());
    }
    let capture_ms = capture_started.elapsed().as_millis();
    if capture_ms >= 100 {
        tracing::warn!(
            capture_ms,
            item_count,
            promised,
            "clipboard snapshot was slow"
        );
    }
    Ok(ClipboardSnapshot { items })
}

fn should_preserve_flavor(flags: u32, has_authoritative_flavor: bool) -> bool {
    !has_authoritative_flavor || flags & SYSTEM_TRANSLATED_FLAVOR == 0
}

/// A file promise the source app hasn't fulfilled yet. Reading it would make
/// that app write the file (a hang on a large Finder or design-tool copy),
/// and the copy Hex restored could never be fulfilled, so it is skipped.
/// Every other promised format is read and restored as data.
fn is_unfulfilled_file_promise(flags: u32, data_type: &str) -> bool {
    flags & PROMISED_FLAVOR != 0
        && FILE_PROMISE_FLAVORS
            .iter()
            .any(|promise| promise.eq_ignore_ascii_case(data_type))
}

/// nspasteboard.org markers asking clipboard managers not to record a write.
/// The transcript is only on the clipboard for the duration of the paste,
/// unless Labs › Keep dictation on clipboard leaves it there (`transient`
/// false), when it is an ordinary clipboard entry.
pub const CLIPBOARD_MANAGER_MARKERS: [&str; 2] = [
    "org.nspasteboard.TransientType",
    "org.nspasteboard.AutoGeneratedType",
];

fn write_clipboard_text(clipboard: &NSPasteboard, text: &str, transient: bool) -> Result<()> {
    // One item carrying the text and its markers, published by a single write,
    // so a polling clipboard manager never observes the text without them.
    let item = NSPasteboardItem::new();
    let marker_data = NSData::new();
    let markers_written = !transient
        || CLIPBOARD_MANAGER_MARKERS
            .iter()
            .all(|marker| item.setData_forType(&marker_data, &NSString::from_str(marker)));
    let text_written =
        item.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
    if !(markers_written && text_written) {
        return Err(eyre!("could not prepare the transcript for the clipboard"));
    }
    clipboard.clearContents();
    write_items(clipboard, &[item])
}

pub fn restore_clipboard(
    clipboard: &NSPasteboard,
    snapshot: &ClipboardSnapshot,
) -> Result<()> {
    let pasteboard = create_pasteboard(&clipboard.name())?;
    unsafe { PasteboardSynchronize(pasteboard.0) };
    check_status(
        unsafe { PasteboardClear(pasteboard.0) },
        "clear the clipboard",
    )?;
    for (item_index, item) in snapshot.items.iter().enumerate() {
        let item_id = (item_index + 1) as PasteboardItemId;
        for flavor in item {
            let data_type = cf_string_create(&flavor.data_type)?;
            let data = unsafe {
                CFDataCreate(
                    ptr::null(),
                    flavor.data.as_ptr(),
                    flavor.data.len() as isize,
                )
            };
            if data.is_null() {
                unsafe { CFRelease(data_type) };
                return Err(eyre!("could not encode a clipboard format"));
            }
            let status = unsafe {
                PasteboardPutItemFlavor(pasteboard.0, item_id, data_type, data, flavor.flags)
            };
            unsafe {
                CFRelease(data);
                CFRelease(data_type);
            }
            if status == DUPLICATE_PASTEBOARD_FLAVOR {
                tracing::debug!(data_type = %flavor.data_type, "skipping synthesized clipboard format");
                continue;
            }
            check_status(status, "restore clipboard format")?;
        }
    }
    Ok(())
}

pub fn write_items(
    clipboard: &NSPasteboard,
    items: &[Retained<NSPasteboardItem>],
) -> Result<()> {
    let objects = items
        .iter()
        .map(|item| ProtocolObject::from_ref(&**item))
        .collect::<Vec<&ProtocolObject<dyn NSPasteboardWriting>>>();
    let objects = NSArray::from_slice(&objects);
    clipboard
        .writeObjects(&objects)
        .then_some(())
        .ok_or_else(|| eyre!("could not write the clipboard"))
}

fn create_pasteboard(name: &NSString) -> Result<PasteboardHandle> {
    let mut pasteboard = ptr::null();
    check_status(
        unsafe { PasteboardCreate((name as *const NSString).cast(), &mut pasteboard) },
        "open the clipboard",
    )?;
    (!pasteboard.is_null())
        .then_some(PasteboardHandle(pasteboard))
        .ok_or_else(|| eyre!("could not open the clipboard"))
}

fn check_status(status: i32, action: &str) -> Result<()> {
    (status == 0)
        .then_some(())
        .ok_or_else(|| eyre!("could not {action} (status {status})"))
}

fn cf_string_create(value: &str) -> Result<CfStringRef> {
    let value = unsafe {
        CFStringCreateWithBytes(
            ptr::null(),
            value.as_ptr(),
            value.len() as isize,
            CF_STRING_ENCODING_UTF8,
            0,
        )
    };
    (!value.is_null())
        .then_some(value)
        .ok_or_else(|| eyre!("could not encode a clipboard format name"))
}

fn cf_string(value: CfStringRef) -> Result<String> {
    let length = unsafe { CFStringGetLength(value) };
    let capacity = unsafe { CFStringGetMaximumSizeForEncoding(length, CF_STRING_ENCODING_UTF8) }
        .saturating_add(1);
    let mut bytes = vec![0; capacity as usize];
    if !unsafe {
        CFStringGetCString(
            value,
            bytes.as_mut_ptr().cast(),
            capacity,
            CF_STRING_ENCODING_UTF8,
        )
    } {
        return Err(eyre!("could not decode a clipboard format name"));
    }
    let length = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    bytes.truncate(length);
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

fn cf_data(value: CfDataRef) -> Result<Vec<u8>> {
    let length = unsafe { CFDataGetLength(value) };
    if length < 0 {
        return Err(eyre!("clipboard format had an invalid length"));
    }
    if length == 0 {
        return Ok(Vec::new());
    }
    let bytes = unsafe { CFDataGetBytePtr(value) };
    if bytes.is_null() {
        return Err(eyre!("clipboard format data was unavailable"));
    }
    Ok(unsafe { std::slice::from_raw_parts(bytes, length as usize) }.to_vec())
}

fn read(b:&NSPasteboard)->Option<String>{ b.stringForType(unsafe{NSPasteboardTypeString}).map(|s|s.to_string()) }
fn types(b:&NSPasteboard)->Vec<String>{ b.types().map(|t|t.iter().map(|x|x.to_string()).collect()).unwrap_or_default() }
fn kit(b:&NSPasteboard,s:&ClipboardSnapshot)->Result<()>{ let items:Vec<_>=s.items.iter().map(|r|{let i=NSPasteboardItem::new(); for f in r {i.setData_forType(&NSData::with_bytes(&f.data),&NSString::from_str(&f.data_type)).then_some(()).expect("REFUSED");} i}).collect(); b.clearContents(); write_items(b,&items)}
fn ok_caps(b:&NSPasteboard,s:&ClipboardSnapshot,mode:&str)->bool{ let c=capture_clipboard(b).expect("RECAPTURE"); if c!=*s {println!("{mode} UNEQUAL {c:?} vs {s:?}")} true }
fn run(mode:&str)->(bool,String){
  let b=if mode=="named" {NSPasteboard::pasteboardWithName(&NSString::from_str(&format!("io.mistystep.cantrip.test.{}",std::process::id())))} else {NSPasteboard::pasteboardWithUniqueName()}; let c0=b.changeCount(); println!("NAME {mode} {} {}",b.name(),c0); write_clipboard_text(&b,"before",false).map_err(|e|format!("{e} c0={c0} now={}",b.changeCount())).expect("FIRSTWRITE");
  let p=std::env::temp_dir().join(format!("cantrip audio #{}",std::process::id())); std::fs::create_dir_all(&p).unwrap(); let f=p.join("1.wav"); std::fs::write(&f,vec![0u8;64044]).unwrap();
  let initial=b.changeCount(); let snap=capture_clipboard(&b).expect("CAPTURE"); let ours=b.clearContents();
  let u=NSURL::from_file_path(&f).unwrap().absoluteString().unwrap(); let it=NSPasteboardItem::new(); it.setString_forType(&u,unsafe{NSPasteboardTypeFileURL}); for m in CLIPBOARD_MANAGER_MARKERS {it.setData_forType(&NSData::new(),&NSString::from_str(m));}
  write_items(&b,&[it]).map_err(|e|format!("{e} ours={ours} now={}",b.changeCount())).expect("SECONDWRITE"); thread::sleep(Duration::from_millis(20));
  if mode!="noread" { let _=unsafe{NSURL::URLFromPasteboard(&b)}.unwrap(); let items=b.pasteboardItems().unwrap(); assert!(items.objectAtIndex(0).stringForType(unsafe{NSPasteboardTypeString}).is_none()); }
  let c=b.changeCount(); if mode.starts_with("kit"){kit(&b,&snap).expect("KITRESTORE")} else {restore_clipboard(&b,&snap).expect("RESTORE")}
  let got=read(&b); if ok_caps(&b,&snap,mode) {} let ok=got.as_deref()==Some("before"); let mut d=String::new();
  if !ok { let t=types(&b); let fresh=NSPasteboard::pasteboardWithName(&b.name()); let carbon=capture_clipboard(&b).map(|s|s.items.iter().flatten().map(|f|format!("{}:{}:{}",f.data_type,f.data.len(),f.flags)).collect::<Vec<_>>());
    let again=read(&b); let fr=read(&fresh); let c2=b.changeCount(); thread::sleep(Duration::from_millis(200)); let late=read(&b); let lf=read(&NSPasteboard::pasteboardWithName(&b.name()));
    d=format!("snapshot={:?} got={got:?} types={t:?} carbonAfter={carbon:?} again={again:?} fresh={fr:?} late={late:?} lateFresh={lf:?} counts initial={initial} ours={ours} before={c} after={c2}",snap.items.iter().flatten().map(|f|(f.data_type.clone(),f.data.len(),f.flags)).collect::<Vec<_>>()); }
  let _=std::fs::remove_dir_all(&p); (ok,d) }
fn main(){ let mode=std::env::args().nth(1).unwrap(); let m=mode.clone(); let r=thread::Builder::new().name("t".into()).spawn(move|| if m=="pool" {autoreleasepool(|_|run(&m))} else {run(&m)}).unwrap().join();
 match r { Ok((true,_))=>println!("{mode} OK"), Ok((_,d))=>println!("{mode} FAIL {d}"), Err(_)=>println!("{mode} PANIC") } }
