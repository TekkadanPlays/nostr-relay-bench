//! Asynchronous UI resource state (`AsyncResource<T>`) for declarative
//! loading, soft reloading, empty-state, ready, and retryable error rendering.

use gpui::SharedString;

/// Lifecycle state of an asynchronous value fetched for UI rendering.
///
/// Unlike bare `Option<Result<T, E>>`, `AsyncResource<T>` preserves the prior value
/// during [`Self::Reloading`] so lists and inspectors stay visible without layout flash.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum AsyncResource<T> {
    #[default]
    Idle,
    Loading,
    Reloading(T),
    Ready(T),
    Failed(SharedString),
}

impl<T> AsyncResource<T> {
    pub fn idle() -> Self {
        Self::Idle
    }

    pub fn loading() -> Self {
        Self::Loading
    }

    pub fn ready(value: T) -> Self {
        Self::Ready(value)
    }

    pub fn failed(message: impl Into<SharedString>) -> Self {
        Self::Failed(message.into())
    }

    /// Transitions into a loading state while preserving any existing `Ready` value as [`Self::Reloading`].
    pub fn begin_load(&mut self) {
        let prev = std::mem::replace(self, Self::Loading);
        *self = match prev {
            Self::Ready(v) | Self::Reloading(v) => Self::Reloading(v),
            Self::Idle | Self::Loading | Self::Failed(_) => Self::Loading,
        };
    }

    pub fn finish_ok(&mut self, value: T) {
        *self = Self::Ready(value);
    }

    pub fn finish_err(&mut self, message: impl Into<SharedString>) {
        *self = Self::Failed(message.into());
    }

    pub fn from_result(result: Result<T, impl Into<SharedString>>) -> Self {
        match result {
            Ok(v) => Self::Ready(v),
            Err(e) => Self::Failed(e.into()),
        }
    }

    pub fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading | Self::Reloading(_))
    }

    pub fn is_reloading(&self) -> bool {
        matches!(self, Self::Reloading(_))
    }

    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready(_) | Self::Reloading(_))
    }

    pub fn is_failed(&self) -> bool {
        matches!(self, Self::Failed(_))
    }

    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Ready(v) | Self::Reloading(v) => Some(v),
            Self::Idle | Self::Loading | Self::Failed(_) => None,
        }
    }

    pub fn value_mut(&mut self) -> Option<&mut T> {
        match self {
            Self::Ready(v) | Self::Reloading(v) => Some(v),
            Self::Idle | Self::Loading | Self::Failed(_) => None,
        }
    }

    pub fn error(&self) -> Option<&SharedString> {
        match self {
            Self::Failed(msg) => Some(msg),
            _ => None,
        }
    }

    pub fn map<U>(&self, f: impl FnOnce(&T) -> U) -> AsyncResource<U> {
        match self {
            Self::Idle => AsyncResource::Idle,
            Self::Loading => AsyncResource::Loading,
            Self::Reloading(v) => AsyncResource::Reloading(f(v)),
            Self::Ready(v) => AsyncResource::Ready(f(v)),
            Self::Failed(msg) => AsyncResource::Failed(msg.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AsyncResource;

    #[test]
    fn begin_load_preserves_ready_value_as_reloading_until_settled() {
        let mut res: AsyncResource<Vec<&'static str>> = AsyncResource::Idle;
        assert!(res.is_idle());
        res.begin_load();
        assert!(matches!(res, AsyncResource::Loading));
        assert!(res.is_loading());
        assert!(res.value().is_none());

        res.finish_ok(vec!["alpha", "beta"]);
        assert!(res.is_ready());
        assert_eq!(res.value().map(Vec::len), Some(2));

        res.begin_load();
        assert!(res.is_reloading());
        assert!(res.is_loading());
        assert!(res.is_ready());
        assert_eq!(res.value().map(Vec::len), Some(2));

        res.finish_err("Timeout reaching endpoint");
        assert!(res.is_failed());
        assert_eq!(res.error().map(|s| s.as_ref()), Some("Timeout reaching endpoint"));

        res.begin_load();
        assert!(matches!(res, AsyncResource::Loading));
    }
}
