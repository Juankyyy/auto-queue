use std::{ffi::c_void, ptr::NonNull, slice};

use windows::{
    Win32::{
        Foundation::E_FAIL,
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC,
            CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HBITMAP,
            HDC, HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
        },
    },
    core::{Error, Result},
};

use crate::vision::{Frame, PixelFormat, supported_pixels};

use super::PhysicalRect;

#[derive(Default)]
pub(super) struct CaptureBuffer {
    dib: Option<Dib>,
}

impl CaptureBuffer {
    pub(super) fn capture(&mut self, region: PhysicalRect) -> Result<()> {
        let (width, height) = region
            .dimensions()
            .ok_or_else(|| Error::new(E_FAIL, "invalid capture rectangle"))?;
        let desktop = ScreenDc::new()?;
        if self
            .dib
            .as_ref()
            .is_none_or(|dib| (dib.width, dib.height) != (width, height))
        {
            self.dib = Some(Dib::new(desktop.0, width, height)?);
        }
        let dib = self.dib.as_mut().expect("capture buffer initialized");
        // The DIB and both DCs are kept alive through the blit and flush.
        unsafe {
            BitBlt(
                dib.dc.0,
                0,
                0,
                width as i32,
                height as i32,
                Some(desktop.0),
                region.left,
                region.top,
                SRCCOPY | CAPTUREBLT,
            )?;
            if !GdiFlush().as_bool() {
                return Err(Error::new(E_FAIL, "GDI capture flush failed"));
            }
        }
        Ok(())
    }

    pub(super) fn frame(&self) -> Frame<'_> {
        let dib = self.dib.as_ref().expect("capture succeeded before use");
        // The initialized top-down DIB owns exactly width * height * 4 bytes.
        // A shared borrow prevents a later blit or drop while this frame is live.
        let pixels = unsafe { slice::from_raw_parts(dib.bits.as_ptr(), dib.byte_count) };
        Frame::new(dib.width, dib.height, PixelFormat::Bgrx8, pixels).expect("validated DIB layout")
    }
}

struct ScreenDc(HDC);

impl ScreenDc {
    fn new() -> Result<Self> {
        let dc = unsafe { GetDC(None) };
        if dc.is_invalid() {
            return Err(Error::new(E_FAIL, "could not open desktop DC"));
        }
        Ok(Self(dc))
    }
}

impl Drop for ScreenDc {
    fn drop(&mut self) {
        unsafe { ReleaseDC(None, self.0) };
    }
}

struct MemoryDc(HDC);

impl Drop for MemoryDc {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}

struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

struct Dib {
    dc: MemoryDc,
    _bitmap: Bitmap,
    previous: HGDIOBJ,
    bits: NonNull<u8>,
    byte_count: usize,
    width: u32,
    height: u32,
}

impl Dib {
    fn new(desktop: HDC, width: u32, height: u32) -> Result<Self> {
        let byte_count = supported_pixels(width, height)
            .ok_or_else(|| Error::new(E_FAIL, "unsupported capture dimensions"))?
            * 4;
        let dc = unsafe { CreateCompatibleDC(Some(desktop)) };
        if dc.is_invalid() {
            return Err(Error::new(
                E_FAIL,
                "could not create a compatible memory DC",
            ));
        }
        let dc = MemoryDc(dc);
        let format = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pointer: *mut c_void = std::ptr::null_mut();
        let bitmap = Bitmap(unsafe {
            CreateDIBSection(
                Some(desktop),
                &format,
                DIB_RGB_COLORS,
                &mut pointer,
                None,
                0,
            )?
        });
        let bits = NonNull::new(pointer.cast::<u8>())
            .ok_or_else(|| Error::new(E_FAIL, "missing DIB buffer"))?;
        // Initialize the entire buffer, including the unused byte per pixel.
        unsafe { bits.as_ptr().write_bytes(0, byte_count) };
        let previous = unsafe { SelectObject(dc.0, bitmap.0.into()) };
        if previous.is_invalid() {
            return Err(Error::new(E_FAIL, "could not select the DIB"));
        }
        Ok(Self {
            dc,
            _bitmap: bitmap,
            previous,
            bits,
            byte_count,
            width,
            height,
        })
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe { SelectObject(self.dc.0, self.previous) };
    }
}
