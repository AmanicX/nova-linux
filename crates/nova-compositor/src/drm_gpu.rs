//! Render into GBM buffers that KMS can scan out directly.
use smithay::{
    backend::{
        allocator::{
            dmabuf::{AsDmabuf, Dmabuf},
            gbm::{GbmAllocator, GbmBuffer, GbmBufferFlags, GbmDevice},
            Allocator, Fourcc, Modifier,
        },
        drm::{
            gbm::{framebuffer_from_bo, GbmFramebuffer},
            DrmDeviceFd, DrmSurface,
        },
        egl::{EGLContext, EGLDisplay},
        renderer::{
            gles::{ffi, GlesRenderer},
            Bind,
        },
    },
    reexports::drm::control::{framebuffer, Device},
};
use std::{error::Error, ffi::CStr, io};

pub struct Gpu {
    pub renderer: GlesRenderer,
    allocator: GbmAllocator<DrmDeviceFd>,
    pub name: String,
    pub kms_fence: bool,
}

pub struct GpuBuffer {
    framebuffer: GbmFramebuffer,
    pub target: Dmabuf,
    _buffer: GbmBuffer,
}

impl GpuBuffer {
    pub fn handle(&self) -> framebuffer::Handle {
        *self.framebuffer.as_ref()
    }
}

impl Gpu {
    pub fn new(fd: &DrmDeviceFd, surface: &DrmSurface) -> Result<Self, Box<dyn Error>> {
        let gbm = GbmDevice::new(fd.clone())?;
        let allocator = GbmAllocator::new(
            gbm.clone(),
            GbmBufferFlags::SCANOUT | GbmBufferFlags::RENDERING,
        );
        // The GBM display and its DRM fd stay alive with the EGL display.
        let display = unsafe { EGLDisplay::new(gbm)? };
        let context = EGLContext::new(&display)?;
        // This newly created context belongs exclusively to this event-loop thread.
        let mut renderer = unsafe { GlesRenderer::new(context)? };
        let name = renderer.with_context(|gl| {
            // GL owns this nul-terminated string while this context is current.
            let name = unsafe { gl.GetString(ffi::RENDERER) };
            if name.is_null() {
                return Err(io::Error::other("GL_RENDERER unavailable"));
            }
            Ok(unsafe { CStr::from_ptr(name.cast()) }
                .to_string_lossy()
                .into_owned())
        })??;
        if ["llvmpipe", "softpipe", "swrast", "software rasterizer"]
            .iter()
            .any(|software| name.to_ascii_lowercase().starts_with(software))
        {
            return Err(io::Error::other(format!("software GL renderer: {name}")).into());
        }
        let properties = surface.get_properties(surface.plane())?;
        let (ids, _) = properties.as_props_and_values();
        let kms_fence = !surface.is_legacy()
            && ids.iter().any(|&id| {
                surface
                    .get_property(id)
                    .is_ok_and(|info| info.name().to_bytes() == b"IN_FENCE_FD")
            });
        Ok(Self {
            renderer,
            allocator,
            name,
            kms_fence,
        })
    }

    pub fn buffers(
        &mut self,
        fd: &DrmDeviceFd,
        width: u16,
        height: u16,
    ) -> Result<[GpuBuffer; 2], Box<dyn Error>> {
        let mut allocate = || -> Result<GpuBuffer, Box<dyn Error>> {
            let buffer = self.allocator.create_buffer(
                width.into(),
                height.into(),
                Fourcc::Xrgb8888,
                &[Modifier::Linear, Modifier::Invalid],
            )?;
            let framebuffer = framebuffer_from_bo(fd, &buffer, true)?;
            let mut target = buffer.export()?;
            // Verify the buffer can be bound before selecting this backend.
            drop(self.renderer.bind(&mut target)?);
            Ok(GpuBuffer {
                framebuffer,
                target,
                _buffer: buffer,
            })
        };
        Ok([allocate()?, allocate()?])
    }
}
