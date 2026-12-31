use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                Kind,
            },
            ImportMem,
        },
    },
    utils::{Logical, Rectangle, Size, Transform},
};
use std::{error::Error, fs::File};

pub struct Wallpaper {
    buffer: MemoryRenderBuffer,
    size: Size<i32, Logical>,
}

impl Wallpaper {
    pub fn configured() -> Option<Self> {
        let path = std::env::var_os("NOVA_WALLPAPER")?;
        let result = File::open(&path)
            .map_err(Box::<dyn Error>::from)
            .and_then(Self::decode);
        match result {
            Ok(wallpaper) => {
                if std::env::var_os("NOVA_SESSION_EVENTS").is_some() {
                    eprintln!("nova-wallpaper loaded");
                }
                Some(wallpaper)
            }
            Err(error) => {
                eprintln!("nova-wallpaper: {path:?}: {error}");
                None
            }
        }
    }

    fn decode(file: File) -> Result<Self, Box<dyn Error>> {
        let mut decoder = png::Decoder::new(file);
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let (width, height) = reader.info().size();
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 16_777_216 {
            return Err("wallpaper exceeds the 16-megapixel limit".into());
        }
        let mut decoded = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut decoded)?;
        let channels = frame.color_type.samples();
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for pixel in decoded[..frame.buffer_size()].chunks_exact(channels) {
            let [red, green, blue] = match frame.color_type {
                png::ColorType::Rgb | png::ColorType::Rgba => [pixel[0], pixel[1], pixel[2]],
                _ => [pixel[0]; 3],
            };
            pixels.extend_from_slice(&u32::from_be_bytes([255, red, green, blue]).to_ne_bytes());
        }
        let size = (width as i32, height as i32).into();
        let buffer = MemoryRenderBuffer::from_slice(
            &pixels,
            Fourcc::Xrgb8888,
            (width as i32, height as i32),
            1,
            Transform::Normal,
            Some(vec![Rectangle::from_size(
                (width as i32, height as i32).into(),
            )]),
        );
        Ok(Self { buffer, size })
    }

    pub fn element<R: ImportMem>(
        &self,
        renderer: &mut R,
        size: Size<i32, Logical>,
    ) -> Result<MemoryRenderBufferRenderElement<R>, R::Error>
    where
        R::TextureId: Send + Clone + 'static,
    {
        let image = self.size.to_f64();
        let output = size.to_f64();
        let scale = (output.w / image.w).max(output.h / image.h);
        let crop = output.downscale(scale);
        let origin = ((image.w - crop.w) / 2., (image.h - crop.h) / 2.);
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            (0., 0.),
            &self.buffer,
            None,
            Some(Rectangle::new(origin.into(), crop)),
            Some(size),
            Kind::Unspecified,
        )
    }
}
