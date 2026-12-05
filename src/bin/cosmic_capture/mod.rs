use super::{stable_window_id, AppData, Snapshot};
use anyhow::{bail, Context, Result};
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
use std::{
    fs::File,
    io::{self, Read},
    os::fd::{AsFd, FromRawFd},
    time::Duration,
};
use wayland_client::{
    delegate_noop,
    protocol::{wl_buffer, wl_output, wl_shm, wl_shm_pool},
    Connection, Dispatch, QueueHandle, WEnum,
};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1, ext_foreign_toplevel_list_v1,
    },
    image_capture_source::v1::client::{
        ext_foreign_toplevel_image_capture_source_manager_v1 as source_manager,
        ext_image_capture_source_v1 as image_source,
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_frame_v1 as frame,
        ext_image_copy_capture_manager_v1 as copy_manager,
        ext_image_copy_capture_session_v1 as session,
    },
};

const CAPTURE_TIMEOUT: Duration = Duration::from_millis(800);
const MAX_BUFFER_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Default)]
pub(super) struct CaptureState {
    size: Option<(u32, u32)>,
    format: Option<wl_shm::Format>,
    constraints_done: bool,
    stopped: bool,
    transform: Option<WEnum<wl_output::Transform>>,
    frame_result: Option<Result<(), WEnum<frame::FailureReason>>>,
}

pub(super) fn write_window_png(window_id: u64) -> Result<()> {
    // Bind only the objects needed for one toplevel capture. The foreign
    // handle belongs to this connection and uses the same identifier as list-windows.
    let (mut snapshot, globals) = Snapshot::connect()?;
    let queue = snapshot.event_queue.handle();
    let source_manager: source_manager::ExtForeignToplevelImageCaptureSourceManagerV1 = globals
        .bind(&queue, 1..=1, ())
        .context("COSMIC toplevel image source protocol is unavailable")?;
    let copy_manager: copy_manager::ExtImageCopyCaptureManagerV1 = globals
        .bind(&queue, 1..=1, ())
        .context("COSMIC image copy capture protocol is unavailable")?;
    let shm: wl_shm::WlShm = globals
        .bind(&queue, 1..=1, ())
        .context("Wayland shared memory is unavailable")?;
    let _toplevels: ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1 = globals
        .bind(&queue, 1..=1, ())
        .context("Wayland foreign toplevel list is unavailable")?;
    snapshot.wait_for_condition(CAPTURE_TIMEOUT, |data| {
        matching_handles(data, window_id).next().is_some()
    })?;
    let source = {
        let mut handles = matching_handles(&snapshot.app_data, window_id);
        let handle = handles
            .next()
            .with_context(|| format!("no live COSMIC toplevel matched window_id {window_id}"))?;
        if handles.next().is_some() {
            bail!("multiple live COSMIC toplevels matched window_id {window_id}");
        }
        source_manager.create_source(handle, &queue, ())
    };
    let capture = copy_manager.create_session(&source, copy_manager::Options::empty(), &queue, ());

    if !snapshot.wait_for_condition(CAPTURE_TIMEOUT, |data| {
        data.capture.constraints_done || data.capture.stopped
    })? {
        bail!("COSMIC did not send window capture buffer constraints");
    }
    let data = &snapshot.app_data.capture;
    if data.stopped {
        bail!("COSMIC stopped window capture before sending buffer constraints");
    }
    let (width, height) = data.size.context("COSMIC did not specify a capture size")?;
    let format = data
        .format
        .context("COSMIC offered no supported 32-bit shared-memory capture format")?;
    let (mut file, byte_count) = capture_file(width, height)?;
    // The checked byte count bounds all sizes and the stride to positive i32s.
    let pool = shm.create_pool(file.as_fd(), byte_count as i32, &queue, ());
    let buffer = pool.create_buffer(
        0,
        width as i32,
        height as i32,
        (width * 4) as i32,
        format,
        &queue,
        (),
    );
    pool.destroy();
    let frame = capture.create_frame(&queue, ());
    frame.attach_buffer(&buffer);
    frame.damage_buffer(0, 0, width as i32, height as i32);
    frame.capture();

    if !snapshot.wait_for_condition(CAPTURE_TIMEOUT, |data| {
        data.capture.frame_result.is_some() || data.capture.stopped
    })? {
        bail!("COSMIC did not deliver a window image before the capture deadline");
    }
    let data = &snapshot.app_data.capture;
    match data.frame_result {
        Some(Ok(())) => {}
        Some(Err(reason)) => bail!("COSMIC window frame capture failed: {reason:?}"),
        None => bail!("COSMIC stopped window capture before delivering the frame"),
    }
    // COSMIC toplevel frames use a normal transform, regardless of the output.
    if data.transform != Some(WEnum::Value(wl_output::Transform::Normal)) {
        bail!(
            "unsupported COSMIC window capture transform: {:?}",
            data.transform
        );
    }
    let mut pixels = vec![0; byte_count];
    file.read_exact(&mut pixels)
        .context("could not read COSMIC window frame from shared memory")?;
    convert_to_rgba(&mut pixels, format);
    PngEncoder::new(io::stdout().lock())
        .write_image(&pixels, width, height, ExtendedColorType::Rgba8)
        .context("failed to write COSMIC window PNG")
}

fn matching_handles(
    data: &AppData,
    window_id: u64,
) -> impl Iterator<Item = &ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1> {
    data.records.iter().filter_map(move |record| {
        if stable_window_id(record.identifier.as_deref()?) == window_id {
            record.foreign.as_ref()
        } else {
            None
        }
    })
}

fn capture_file(width: u32, height: u32) -> Result<(File, usize)> {
    let byte_count = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .filter(|&bytes| (1..=MAX_BUFFER_BYTES).contains(&bytes))
        .with_context(|| format!("unsupported COSMIC capture buffer size {width}x{height}"))?;
    // SAFETY: the name is NUL-terminated and a successful call returns an owned fd.
    let fd = unsafe { libc::memfd_create(c"cul-cosmic-capture".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error()).context("failed to create capture buffer");
    }
    // SAFETY: the descriptor was returned by memfd_create and has no other owner.
    let file = unsafe { File::from_raw_fd(fd) };
    file.set_len(byte_count)
        .context("failed to size COSMIC capture buffer")?;
    Ok((file, byte_count as usize))
}

fn convert_to_rgba(pixels: &mut [u8], format: wl_shm::Format) {
    let red_first = matches!(format, wl_shm::Format::Abgr8888 | wl_shm::Format::Xbgr8888);
    let has_alpha = matches!(format, wl_shm::Format::Abgr8888 | wl_shm::Format::Argb8888);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let [first, green, third, alpha] = *pixel;
        let (red, blue) = if red_first {
            (first, third)
        } else {
            (third, first)
        };
        let alpha = if has_alpha { alpha } else { 255 };
        let unpremultiply = |channel: u8| match alpha {
            0 => 0,
            255 => channel,
            alpha => {
                let alpha = u16::from(alpha);
                ((u16::from(channel) * 255 + alpha / 2) / alpha).min(255) as u8
            }
        };
        *pixel = [
            unpremultiply(red),
            unpremultiply(green),
            unpremultiply(blue),
            alpha,
        ];
    }
}

delegate_noop!(AppData: ignore wl_shm::WlShm);
delegate_noop!(AppData: ignore wl_shm_pool::WlShmPool);
delegate_noop!(AppData: ignore wl_buffer::WlBuffer);
delegate_noop!(AppData: ignore source_manager::ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(AppData: ignore image_source::ExtImageCaptureSourceV1);
delegate_noop!(AppData: ignore copy_manager::ExtImageCopyCaptureManagerV1);

impl Dispatch<session::ExtImageCopyCaptureSessionV1, ()> for AppData {
    fn event(
        data: &mut Self,
        _: &session::ExtImageCopyCaptureSessionV1,
        event: session::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let capture = &mut data.capture;
        match event {
            session::Event::BufferSize { width, height } => capture.size = Some((width, height)),
            session::Event::ShmFormat {
                format:
                    WEnum::Value(
                        format @ (wl_shm::Format::Abgr8888
                        | wl_shm::Format::Xbgr8888
                        | wl_shm::Format::Argb8888
                        | wl_shm::Format::Xrgb8888),
                    ),
            } => {
                capture.format.get_or_insert(format);
            }
            session::Event::Done => capture.constraints_done = true,
            session::Event::Stopped => capture.stopped = true,
            _ => {}
        }
    }
}

impl Dispatch<frame::ExtImageCopyCaptureFrameV1, ()> for AppData {
    fn event(
        data: &mut Self,
        _: &frame::ExtImageCopyCaptureFrameV1,
        event: frame::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let capture = &mut data.capture;
        match event {
            frame::Event::Transform { transform } => capture.transform = Some(transform),
            frame::Event::Ready => capture.frame_result = Some(Ok(())),
            frame::Event::Failed { reason } => capture.frame_result = Some(Err(reason)),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_cosmic_shm_pixels_to_rgba() {
        let mut pixels = [128, 64, 0, 128, 0, 0, 255, 255];
        convert_to_rgba(&mut pixels, wl_shm::Format::Abgr8888);
        assert_eq!(pixels, [255, 128, 0, 128, 0, 0, 255, 255]);

        let mut pixel = [220, 120, 20, 0];
        convert_to_rgba(&mut pixel, wl_shm::Format::Xrgb8888);
        assert_eq!(pixel, [20, 120, 220, 255]);
    }

    #[test]
    fn rejects_invalid_or_oversized_capture_dimensions() {
        assert!(capture_file(0, 32).is_err());
        assert!(capture_file(8192, 8192).is_err());
        assert!(capture_file(u32::MAX, u32::MAX).is_err());
        let (_, byte_count) = capture_file(3840, 2160).unwrap();
        assert_eq!(byte_count, 3840 * 2160 * 4);
    }
}
