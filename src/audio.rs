//! Android output-mix equalizer. Session 0 is a best-effort legacy route:
//! some manufacturers reject it, or accept it without processing other apps.
//! Keep native objects alive while enabled and release them on bypass/unmount.

pub const FREQUENCIES: [f32; 5] = [60.0, 230.0, 910.0, 3600.0, 14000.0];

/// Combine the graphic EQ with low/high shelves. Both the curve and Android
/// use this function so their gain calculations agree. Hardware clamps again
/// to its own supported range before receiving millibel values.
pub fn gains(bands: [i32; 5], bass: i32, treble: i32) -> [f32; 5] {
    std::array::from_fn(|i| {
        let low = [1.0, 0.5, 0.0, 0.0, 0.0][i];
        let high = [0.0, 0.0, 0.0, 0.5, 1.0][i];
        (bands[i] as f32 + bass as f32 * low + treble as f32 * high).clamp(-12.0, 12.0)
    })
}

#[cfg(target_os = "android")]
pub use android::AudioEngine;

#[cfg(not(target_os = "android"))]
#[derive(Default)]
pub struct AudioEngine;

#[cfg(not(target_os = "android"))]
impl AudioEngine {
    pub fn apply(&mut self, enabled: bool, _: [f32; 5]) -> Result<String, String> {
        if enabled {
            Err("Audio effects require Android.".into())
        } else {
            Ok("Bypassed".into())
        }
    }
}

#[cfg(target_os = "android")]
mod android {
    use super::FREQUENCIES;
    use jni::{
        objects::{GlobalRef, JShortArray, JString, JValue},
        JNIEnv, JavaVM,
    };

    #[derive(Default)]
    pub struct AudioEngine {
        equalizer: Option<GlobalRef>,
    }

    // The VM is owned by Android for the lifetime of the process. Tao initializes
    // ndk-context before mounting the Dioxus component tree.
    fn vm() -> Result<JavaVM, String> {
        let context = ndk_context::android_context();
        unsafe { JavaVM::from_raw(context.vm().cast()) }.map_err(|e| e.to_string())
    }

    fn interpolate(frequency: f32, levels: [f32; 5]) -> f32 {
        if frequency <= FREQUENCIES[0] {
            return levels[0];
        }
        for i in 1..5 {
            if frequency <= FREQUENCIES[i] {
                let fraction = (frequency / FREQUENCIES[i - 1]).ln()
                    / (FREQUENCIES[i] / FREQUENCIES[i - 1]).ln();
                return levels[i - 1] + (levels[i] - levels[i - 1]) * fraction;
            }
        }
        levels[4]
    }

    fn check_status(status: i32) -> jni::errors::Result<()> {
        if status == 0 {
            Ok(())
        } else {
            Err(jni::errors::Error::JniCall(jni::errors::JniError::Other(
                status,
            )))
        }
    }

    impl AudioEngine {
        pub fn apply(&mut self, enabled: bool, levels: [f32; 5]) -> Result<String, String> {
            let vm = vm()?;
            let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
            let result = env.with_local_frame(32, |env| self.apply_inner(env, enabled, levels));
            match result {
                Ok(message) => Ok(message),
                Err(error) => {
                    // Clear Java exceptions before any further JNI calls, including release.
                    let detail = if env.exception_check().unwrap_or(false) {
                        let exception = env.exception_occurred().ok();
                        let _ = env.exception_clear();
                        exception
                            .and_then(|e| {
                                env.call_method(e, "toString", "()Ljava/lang/String;", &[])
                                    .ok()
                            })
                            .and_then(|v| v.l().ok())
                            .and_then(|s| {
                                let string = JString::from(s);
                                let text = env.get_string(&string).ok().map(Into::<String>::into);
                                text
                            })
                    } else {
                        None
                    };
                    let _ = env.exception_clear();
                    self.release(&mut env);
                    Err(detail.unwrap_or_else(|| format!("Android equalizer unavailable: {error}")))
                }
            }
        }

        fn apply_inner(
            &mut self,
            env: &mut JNIEnv,
            enabled: bool,
            levels: [f32; 5],
        ) -> jni::errors::Result<String> {
            if !enabled {
                self.release(env);
                return Ok("Bypassed".into());
            }
            if self.equalizer.is_none() {
                let object = env.new_object(
                    "android/media/audiofx/Equalizer",
                    "(II)V",
                    &[JValue::Int(0), JValue::Int(0)],
                )?;
                self.equalizer = Some(env.new_global_ref(object)?);
            }
            let eq = self.equalizer.as_ref().unwrap().as_obj();
            if !env.call_method(eq, "hasControl", "()Z", &[])?.z()? {
                return Err(jni::errors::Error::JniCall(jni::errors::JniError::Other(
                    -5,
                )));
            }
            let count = env.call_method(eq, "getNumberOfBands", "()S", &[])?.s()?;
            if count <= 0 {
                return Err(jni::errors::Error::JniCall(jni::errors::JniError::Other(
                    -3,
                )));
            }
            let range =
                JShortArray::from(env.call_method(eq, "getBandLevelRange", "()[S", &[])?.l()?);
            let mut limits = [0_i16; 2];
            env.get_short_array_region(&range, 0, &mut limits)?;
            for band in 0..count {
                let hz = env
                    .call_method(eq, "getCenterFreq", "(S)I", &[JValue::Short(band)])?
                    .i()? as f32
                    / 1000.0;
                let gain = (interpolate(hz, levels) * 100.0)
                    .round()
                    .clamp(limits[0] as f32, limits[1] as f32) as i16;
                env.call_method(
                    eq,
                    "setBandLevel",
                    "(SS)V",
                    &[JValue::Short(band), JValue::Short(gain)],
                )?;
            }
            let status = env
                .call_method(eq, "setEnabled", "(Z)I", &[JValue::Bool(1)])?
                .i()?;
            check_status(status)?;
            if !env.call_method(eq, "getEnabled", "()Z", &[])?.z()? {
                return Err(jni::errors::Error::JniCall(jni::errors::JniError::Other(
                    -5,
                )));
            }
            Ok(format!("Enabled · {count} device bands"))
        }

        fn release(&mut self, env: &mut JNIEnv) {
            if let Some(eq) = self.equalizer.take() {
                let _ = env.call_method(eq.as_obj(), "release", "()V", &[]);
                let _ = env.exception_clear();
            }
        }
    }

    impl Drop for AudioEngine {
        fn drop(&mut self) {
            if let Ok(vm) = vm() {
                if let Ok(mut env) = vm.attach_current_thread() {
                    self.release(&mut env);
                };
            }
        }
    }
}
