use std::{
    error::Error,
    io::{self, Write},
    time::{Duration, Instant},
};

use ashpd::desktop::{
    screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType},
    PersistMode,
};
use jpeg_encoder::{ColorType, Encoder};
use pipewire as pw;
use pw::{properties::properties, spa};

const FRAME_INTERVAL: Duration = Duration::from_millis(66);
const JPEG_QUALITY: u8 = 68;

struct FrameState {
    format: spa::param::video::VideoInfoRaw,
    last_frame: Option<Instant>,
}

fn convert_to_rgb(
    source: &[u8],
    offset: usize,
    valid_size: usize,
    stride: i32,
    width: u32,
    height: u32,
    format: spa::param::video::VideoFormat,
) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || width > u16::MAX as u32 || height > u16::MAX as u32 {
        return None;
    }

    let width_usize = usize::try_from(width).ok()?;
    let height_usize = usize::try_from(height).ok()?;
    let row_bytes = width_usize.checked_mul(4)?;
    let stride = usize::try_from(stride).ok()?;
    if stride < row_bytes {
        return None;
    }

    let required = stride
        .checked_mul(height_usize.saturating_sub(1))?
        .checked_add(row_bytes)?;
    if required > valid_size {
        return None;
    }

    let end = offset.checked_add(valid_size)?;
    let frame = source.get(offset..end)?;
    if frame.len() < required {
        return None;
    }

    let mut rgb = Vec::with_capacity(width_usize.checked_mul(height_usize)?.checked_mul(3)?);

    for y in 0..height_usize {
        let row_start = y.checked_mul(stride)?;
        let row = frame.get(row_start..row_start.checked_add(row_bytes)?)?;

        for pixel in row.chunks_exact(4) {
            match format {
                spa::param::video::VideoFormat::BGRx | spa::param::video::VideoFormat::BGRA => {
                    rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
                }
                spa::param::video::VideoFormat::RGBx | spa::param::video::VideoFormat::RGBA => {
                    rgb.extend_from_slice(&[pixel[0], pixel[1], pixel[2]]);
                }
                _ => return None,
            }
        }
    }

    Some(rgb)
}

async fn run_capture() -> Result<(), Box<dyn Error>> {
    // The desktop portal displays the system-owned source picker and consent prompt.
    let proxy = Screencast::new().await?;
    let session = proxy.create_session(Default::default()).await?;

    proxy
        .select_sources(
            &session,
            SelectSourcesOptions::default()
                .set_cursor_mode(CursorMode::EMBEDDED)
                .set_sources(SourceType::MONITOR | SourceType::WINDOW)
                .set_multiple(false)
                .set_persist_mode(PersistMode::DoNot),
        )
        .await?;

    let response = proxy
        .start(&session, None, Default::default())
        .await?
        .response()?;

    let screen_stream = response
        .streams()
        .first()
        .ok_or("The desktop did not return a selected screen stream")?;
    let node_id = screen_stream.pipe_wire_node_id();

    let remote_fd = proxy
        .open_pipe_wire_remote(&session, Default::default())
        .await?;

    // Keep the portal proxy and session alive while PipeWire is streaming.
    start_pipewire_stream(node_id, remote_fd)?;
    Ok(())
}

fn start_pipewire_stream(
    node_id: u32,
    remote_fd: std::os::fd::OwnedFd,
) -> Result<(), Box<dyn Error>> {
    pw::init();

    let mainloop = pw::main_loop::MainLoopBox::new(None)?;
    let context = pw::context::ContextBox::new(mainloop.loop_(), None)?;
    let core = context.connect_fd(remote_fd, None)?;

    let stream = pw::stream::StreamBox::new(
        &core,
        "comfortable-agent-screen",
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )?;

    let state = FrameState {
        format: Default::default(),
        last_frame: None,
    };

    let _listener = stream
        .add_local_listener_with_user_data(state)
        .state_changed(|_, _, old, new| {
            eprintln!("Screen stream: {:?} -> {:?}", old, new);
        })
        .param_changed(|_, state, id, param| {
            let Some(param) = param else {
                return;
            };
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }

            let (media_type, media_subtype) = match spa::param::format_utils::parse_format(param) {
                Ok(value) => value,
                Err(_) => return,
            };

            if media_type != spa::param::format::MediaType::Video
                || media_subtype != spa::param::format::MediaSubtype::Raw
            {
                return;
            }

            if state.format.parse(param).is_err() {
                eprintln!("Could not parse the negotiated screen format.");
                return;
            }

            eprintln!(
                "Screen stream format: {:?}, {}x{}",
                state.format.format(),
                state.format.size().width,
                state.format.size().height
            );
        })
        .process(|stream, state| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };

            let datas = buffer.datas_mut();
            let Some(data) = datas.first_mut() else {
                return;
            };

            let (offset, valid_size, stride) = {
                let chunk = data.chunk();
                (
                    chunk.offset() as usize,
                    chunk.size() as usize,
                    chunk.stride(),
                )
            };

            let Some(source) = data.data() else {
                // DMA-BUF-only buffers are intentionally skipped until a safe,
                // format-aware mapping path is available.
                return;
            };

            let now = Instant::now();
            if state
                .last_frame
                .is_some_and(|last| now.duration_since(last) < FRAME_INTERVAL)
            {
                return;
            }

            let size = state.format.size();
            let format = state.format.format();
            let Some(rgb) = convert_to_rgb(
                source,
                offset,
                valid_size,
                stride,
                size.width,
                size.height,
                format,
            ) else {
                return;
            };

            let mut jpeg = Vec::with_capacity(rgb.len() / 5);
            if Encoder::new(&mut jpeg, JPEG_QUALITY)
                .encode(&rgb, size.width as u16, size.height as u16, ColorType::Rgb)
                .is_err()
            {
                return;
            }

            let Ok(frame_length) = u32::try_from(jpeg.len()) else {
                return;
            };

            // stdout is a private framed JPEG pipe to the parent desktop process.
            let mut output = io::stdout().lock();
            if output.write_all(&frame_length.to_le_bytes()).is_err()
                || output.write_all(&jpeg).is_err()
                || output.flush().is_err()
            {
                return;
            }

            state.last_frame = Some(now);
        })
        .register()?;

    let format = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaType,
            Id,
            spa::param::format::MediaType::Video
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaSubtype,
            Id,
            spa::param::format::MediaSubtype::Raw
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            spa::param::video::VideoFormat::BGRx,
            spa::param::video::VideoFormat::RGBx,
            spa::param::video::VideoFormat::RGBA,
            spa::param::video::VideoFormat::BGRA
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            spa::utils::Rectangle {
                width: 320,
                height: 240
            },
            spa::utils::Rectangle {
                width: 1,
                height: 1
            },
            spa::utils::Rectangle {
                width: 4096,
                height: 4096
            }
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction { num: 15, denom: 1 },
            spa::utils::Fraction { num: 1, denom: 1 },
            spa::utils::Fraction { num: 30, denom: 1 }
        ),
    );

    let serialized = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(format),
    )?
    .0
    .into_inner();

    let pod = spa::pod::Pod::from_bytes(&serialized)
        .ok_or_else(|| std::io::Error::other("Could not deserialize the PipeWire video format"))?;
    let mut params = [pod];
    stream.connect(
        spa::utils::Direction::Input,
        Some(node_id),
        pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;

    eprintln!("Screen capture stream connected.");
    mainloop.run();
    Ok(())
}

pub fn run_worker() {
    let result = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime.block_on(run_capture()),
        Err(error) => {
            eprintln!("Could not start the screen capture runtime: {error}");
            std::process::exit(1);
        }
    };

    if let Err(error) = result {
        eprintln!("Screen capture stopped: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_bgrx_pixels_to_rgb() {
        let source = [10, 20, 30, 255];
        let rgb = convert_to_rgb(
            &source,
            0,
            source.len(),
            4,
            1,
            1,
            spa::param::video::VideoFormat::BGRx,
        );

        assert_eq!(rgb, Some(vec![30, 20, 10]));
    }

    #[test]
    fn rejects_a_frame_with_an_invalid_stride() {
        let source = [10, 20, 30, 255];
        let rgb = convert_to_rgb(
            &source,
            0,
            source.len(),
            3,
            1,
            1,
            spa::param::video::VideoFormat::BGRx,
        );

        assert_eq!(rgb, None);
    }

    #[test]
    fn rejects_a_frame_with_insufficient_buffer_data() {
        let source = [10, 20, 30];
        let rgb = convert_to_rgb(
            &source,
            0,
            source.len(),
            4,
            1,
            1,
            spa::param::video::VideoFormat::BGRx,
        );

        assert_eq!(rgb, None);
    }
}
