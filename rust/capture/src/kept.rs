//! The newest frame, kept on the graphics card: what is asked of it is all that is brought
//! over, at any time, though a still screen sends no further frames.

use std::sync::{Mutex, MutexGuard, PoisonError};

use windows::Win32::Graphics::Direct3D11::{
    ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX, D3D11_CPU_ACCESS_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING,
};

/// Four bytes a pixel: blue, green, red, alpha.
const BYTES: usize = 4;

/// What was brought over of a frame.
pub struct Part {
    /// The whole frame's width and height.
    pub size: (usize, usize),
    /// [left, top, width, height] of the frame that `bgra` holds.
    pub part: [usize; 4],
    pub bgra: Vec<u8>,
}

struct Frame {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    whole: ID3D11Texture2D,
    described: D3D11_TEXTURE2D_DESC,
    /// Where the CPU reads from, made again when another size is asked for.
    staging: Option<(ID3D11Texture2D, (u32, u32))>,
}

// SAFETY: a Direct3D 11 device and its textures may be used from any thread. The context may
// only be used by one thread at a time, and every use of it here is made holding the lock of
// `Kept`.
unsafe impl Send for Frame {}

#[derive(Default)]
pub struct Kept {
    frame: Mutex<Option<Frame>>,
}

impl Kept {
    fn frame(&self) -> MutexGuard<'_, Option<Frame>> {
        // A thread that died holding it left a frame that the next one replaces.
        self.frame.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a copy of `arrived`, without it leaving the graphics card.
    pub fn take(
        &self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        arrived: &ID3D11Texture2D,
    ) -> windows::core::Result<()> {
        let mut described = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: writes to the description given.
        unsafe { arrived.GetDesc(&mut described) };
        let mut slot = self.frame();
        let fits = slot.as_ref().is_some_and(|kept| {
            kept.device == *device
                && (kept.described.Width, kept.described.Height)
                    == (described.Width, described.Height)
        });
        if !fits {
            let described = D3D11_TEXTURE2D_DESC {
                MipLevels: 1,
                ArraySize: 1,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: 0,
                CPUAccessFlags: 0,
                MiscFlags: 0,
                ..described
            };
            *slot = Some(Frame {
                device: device.clone(),
                context: context.clone(),
                whole: texture(device, &described)?,
                described,
                staging: None,
            });
        }
        if let Some(kept) = slot.as_ref() {
            // SAFETY: both textures are of this device, of one size and format; the lock
            // is held.
            unsafe {
                kept.context.CopyResource(&kept.whole, arrived);
                kept.context.Flush();
            }
        }
        Ok(())
    }

    /// Brings over the (left, top, right, bottom) that `wanted` names for a frame of the
    /// kept size; None if there is no frame or nothing is wanted of it.
    pub fn read(&self, wanted: impl FnOnce((usize, usize)) -> Option<[usize; 4]>) -> Option<Part> {
        let mut slot = self.frame();
        let kept = slot.as_mut()?;
        let size = (
            kept.described.Width as usize,
            kept.described.Height as usize,
        );
        let [left, top, right, bottom] = wanted(size)?;
        if left >= right || top >= bottom || right > size.0 || bottom > size.1 {
            return None;
        }
        let (across, down) = (right - left, bottom - top);
        let needed = (across as u32, down as u32);
        if kept.staging.as_ref().is_none_or(|(_, had)| *had != needed) {
            let described = D3D11_TEXTURE2D_DESC {
                Width: needed.0,
                Height: needed.1,
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..kept.described
            };
            // None if the card refuses; the next look asks again.
            kept.staging = Some((texture(&kept.device, &described).ok()?, needed));
        }
        let (staging, _) = kept.staging.as_ref()?;
        let from = D3D11_BOX {
            left: left as u32,
            top: top as u32,
            front: 0,
            right: right as u32,
            bottom: bottom as u32,
            back: 1,
        };
        let mut bgra = Vec::with_capacity(across * down * BYTES);
        // SAFETY: the box lies inside the kept frame and is as large as `staging`; the lock
        // is held. A mapped staging texture has `down` rows, `RowPitch` bytes apart, of
        // which the first `across * BYTES` are pixels, and is read before it is unmapped.
        unsafe {
            kept.context
                .CopySubresourceRegion(staging, 0, 0, 0, 0, &kept.whole, 0, Some(&from));
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            kept.context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .ok()?;
            let rows = mapped.pData.cast::<u8>().cast_const();
            for row in 0..down {
                let start = rows.add(row * mapped.RowPitch as usize);
                bgra.extend_from_slice(std::slice::from_raw_parts(start, across * BYTES));
            }
            kept.context.Unmap(staging, 0);
        }
        Some(Part {
            size,
            part: [left, top, across, down],
            bgra,
        })
    }
}

fn texture(
    device: &ID3D11Device,
    described: &D3D11_TEXTURE2D_DESC,
) -> windows::core::Result<ID3D11Texture2D> {
    let mut made = None;
    // SAFETY: the description and the place for the texture live through the call.
    unsafe { device.CreateTexture2D(described, None, Some(&mut made))? };
    made.ok_or_else(windows::core::Error::empty)
}
