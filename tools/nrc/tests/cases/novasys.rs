// extern: nova_sys=../../libs/nova-sys/src/lib.rs
// Nova's own kernel interface crate, compiled by nrc: every size and constant must be what rustc says.
#![no_main]
#![allow(warnings)]
include!("common.rs");

extern crate nova_sys;
use core::mem::size_of;
use nova_sys::gui::{ev, wf, GuiEvent, GuiSurface};
use nova_sys::{Guid, LogEntry, Services};

unsafe fn size(label: *const u8, n: usize) {
    show(label, n as i64);
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    size(b"Guid\0".as_ptr(), size_of::<Guid>());
    size(b"SystemTable\0".as_ptr(), size_of::<nova_sys::SystemTable>());
    size(b"BootServices\0".as_ptr(), size_of::<nova_sys::BootServices>());
    size(b"FileProtocol\0".as_ptr(), size_of::<nova_sys::FileProtocol>());
    size(b"FileInfoHeader\0".as_ptr(), size_of::<nova_sys::FileInfoHeader>());
    size(b"Services\0".as_ptr(), size_of::<Services>());
    size(b"LogEntry\0".as_ptr(), size_of::<LogEntry>());
    size(b"EndpointDescriptor\0".as_ptr(), size_of::<nova_sys::UsbEndpointDescriptor>());
    size(b"SerialMode\0".as_ptr(), size_of::<nova_sys::SerialMode>());
    size(b"Gui\0".as_ptr(), size_of::<nova_sys::gui::Gui>());
    size(b"GuiEvent\0".as_ptr(), size_of::<GuiEvent>());
    size(b"GuiSurface\0".as_ptr(), size_of::<GuiSurface>());
    size(b"Host\0".as_ptr(), size_of::<nova_sys::desktop::Host>());
    size(b"name offset\0".as_ptr(), nova_sys::FILE_INFO_NAME_OFFSET);
    show(b"version\0".as_ptr(), nova_sys::SERVICES_VERSION as i64);
    show(b"not found\0".as_ptr(), (nova_sys::NOT_FOUND & 0xffff) as i64);
    show(b"error bit\0".as_ptr(), (nova_sys::NOT_FOUND >> 63) as i64);
    show(b"create\0".as_ptr(), (nova_sys::FILE_MODE_CREATE >> 60) as i64);
    show(b"key event\0".as_ptr(), ev::KEY as i64);
    show(b"gui none\0".as_ptr(), nova_sys::gui::NORMAL as i64);
    show(b"fullscreen\0".as_ptr(), wf::FULLSCREEN as i64);
    show(b"guid\0".as_ptr(), nova_sys::NOVA_SERVICES_GUID.a as i64);
    show(b"guid byte\0".as_ptr(), nova_sys::GOP_GUID.d[7] as i64);
    show(b"empty log\0".as_ptr(), LogEntry::EMPTY.text.len() as i64);
    show(b"desktop\0".as_ptr(), nova_sys::desktop::VERSION as i64);
    show(b"name\0".as_ptr(), nova_sys::desktop::SERVICE_NAME.len() as i64);
    0
}
