//! Each worker owns its codec. Java never stores a reference to a frame.
use super::{with_activity, GlobalRef, JValue};
use std::path::Path;
pub(crate) struct Movie(GlobalRef);

impl Movie {
    pub(crate) fn writer(
        path: &Path,
        w: u32,
        h: u32,
        fps: f32,
        audio: Option<&(tempfile::NamedTempFile, bool)>,
    ) -> Result<Self, String> {
        with_activity(
            "Cannot start Android AVC/AAC export. Try a lower resolution or frame rate.",
            |env, activity| {
                let path = env.new_string(path.to_string_lossy())?;
                let sound = env.new_string(
                    audio
                        .map(|(file, _)| file.path().to_string_lossy())
                        .unwrap_or_default(),
                )?;
                let writer = env
                    .call_method(
                        activity,
                        "openVideoWriter",
                        "(Ljava/lang/String;IIFLjava/lang/String;Z)Ljava/lang/Object;",
                        &[
                            (&path).into(),
                            JValue::Int(w as i32),
                            JValue::Int(h as i32),
                            JValue::Float(fps),
                            (&sound).into(),
                            JValue::Bool(audio.is_some_and(|a| a.1).into()),
                        ],
                    )?
                    .l()?;
                env.new_global_ref(writer).map(Self)
            },
        )
    }
    pub(crate) fn finish(&mut self, end: i64) -> Result<(), String> {
        with_activity("Could not finalize Android MP4", |env, _| {
            env.call_method(&self.0, "finish", "(J)V", &[JValue::Long(end)])
                .map(|_| ())
        })
    }
    pub(crate) fn reader(
        path: &Path,
        [w, h]: [usize; 2],
        constant_fps: f64,
    ) -> Result<Self, String> {
        with_activity("Android cannot open this video", |env, activity| {
            let path = env.new_string(path.to_string_lossy())?;
            let reader = env
                .call_method(
                    activity,
                    "openVideoReader",
                    "(Ljava/lang/String;IID)Ljava/lang/Object;",
                    &[
                        (&path).into(),
                        JValue::Int(w as i32),
                        JValue::Int(h as i32),
                        JValue::Double(constant_fps),
                    ],
                )?
                .l()?;
            env.new_global_ref(reader).map(Self)
        })
    }

    pub(crate) fn transfer(&self, us: i64, data: &mut [u8]) -> Result<(), String> {
        with_activity("Android could not process the video frame", |env, _| {
            // SAFETY: a synchronous call, exclusive borrow, exact capacity.
            // Both transfer implementations finish copying before returning.
            let bytes = unsafe { env.new_direct_byte_buffer(data.as_mut_ptr(), data.len())? };
            env.call_method(
                &self.0,
                "transfer",
                "(JLjava/nio/ByteBuffer;)V",
                &[JValue::Long(us), (&bytes).into()],
            )?;
            Ok(())
        })
    }
}
impl Drop for Movie {
    fn drop(&mut self) {
        let _ = with_activity("Close video", |env, _| {
            env.call_method(&self.0, "close", "()V", &[]).map(|_| ())
        });
    }
}
