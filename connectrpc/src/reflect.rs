//! Reading request and response messages through buffa reflection, with the
//! `reflect` feature.

#[cfg(feature = "reflect")]
use buffa::view::ViewReborrow;
#[cfg(feature = "reflect")]
pub use buffa_descriptor::reflect::ReflectMessage;

#[cfg(feature = "reflect")]
use crate::codec::JsonDeserialize;
#[cfg(feature = "reflect")]
use crate::{ConnectError, Payload};

/// A method's request or response message type, recorded so that
/// interceptors can read messages with `RequestContext::reflect_request` and
/// `RequestContext::reflect_response`.
///
/// Generated code creates one per message type with [`MessageType::of`].
#[derive(Clone, Copy)]
pub struct MessageType {
    #[cfg(feature = "reflect")]
    full_name: &'static str,
    #[cfg(feature = "reflect")]
    reflect: for<'a> fn(&'a Payload) -> Result<&'a dyn ReflectMessage, ConnectError>,
}

impl MessageType {
    /// The message type `M`, whose view must implement buffa's
    /// `ReflectMessage`, as views generated with vtable reflection do.
    #[cfg(feature = "reflect")]
    #[must_use]
    pub const fn of<M>() -> Self
    where
        M: buffa::HasMessageView + buffa::MessageName + JsonDeserialize + 'static,
        M::View<'static>: ViewReborrow + 'static,
        for<'b> <M::View<'static> as ViewReborrow>::Reborrowed<'b>: ReflectMessage,
    {
        Self {
            full_name: M::FULL_NAME,
            reflect: reflect_as::<M>,
        }
    }

    /// The message type `M`. Without the `reflect` feature, this carries
    /// nothing.
    #[cfg(not(feature = "reflect"))]
    #[must_use]
    pub const fn of<M>() -> Self {
        Self {}
    }

    #[cfg(feature = "reflect")]
    pub(crate) fn reflect<'a>(
        &self,
        payload: &'a Payload,
    ) -> Result<&'a dyn ReflectMessage, ConnectError> {
        (self.reflect)(payload)
    }
}

// Compare by name, since function pointers can't be compared reliably.
impl PartialEq for MessageType {
    #[cfg(feature = "reflect")]
    fn eq(&self, other: &Self) -> bool {
        self.full_name == other.full_name
    }

    #[cfg(not(feature = "reflect"))]
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for MessageType {}

impl std::fmt::Debug for MessageType {
    #[cfg(feature = "reflect")]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.full_name)
    }

    #[cfg(not(feature = "reflect"))]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MessageType")
    }
}

/// Decodes `payload` as the view of `M`, caching it for the handler, and
/// returns its reflection.
#[cfg(feature = "reflect")]
fn reflect_as<M>(payload: &Payload) -> Result<&dyn ReflectMessage, ConnectError>
where
    M: buffa::HasMessageView + JsonDeserialize + 'static,
    M::View<'static>: ViewReborrow + 'static,
    for<'b> <M::View<'static> as ViewReborrow>::Reborrowed<'b>: ReflectMessage,
{
    let view = payload.cached_view::<M::View<'static>>()?;
    Ok(view.reborrow())
}

#[cfg(all(test, feature = "reflect"))]
mod tests {
    use buffa::Message as _;
    use buffa_types::google::protobuf::__buffa::view::DurationView;
    use buffa_types::google::protobuf::{Duration, Timestamp};

    use super::*;
    use crate::{CodecFormat, ErrorCode, RequestContext};

    fn payload() -> Payload {
        let duration = Duration {
            seconds: 5,
            ..Default::default()
        };
        Payload::new(duration.encode_to_vec().into(), CodecFormat::Proto)
    }

    fn malformed() -> Payload {
        Payload::new(vec![0xff].into(), CodecFormat::Proto)
    }

    fn context() -> RequestContext {
        RequestContext::new(http::HeaderMap::new())
            .with_request_type(Some(MessageType::of::<Duration>()))
            .with_response_type(Some(MessageType::of::<Duration>()))
    }

    fn code<T>(result: Option<Result<T, ConnectError>>) -> ErrorCode {
        result.unwrap().err().unwrap().code
    }

    #[test]
    fn reflects_and_caches_the_message() {
        let payload = payload();
        let message = context().reflect_request(&payload).unwrap().unwrap();
        assert_eq!(
            message.message_descriptor().full_name(),
            "google.protobuf.Duration"
        );
        // The view is cached for the handler.
        let view = payload.take_view::<DurationView<'static>>().unwrap();
        assert_eq!(view.reborrow().seconds, 5);
    }

    #[test]
    fn unrecorded_type_is_none() {
        let context = RequestContext::new(http::HeaderMap::new());
        assert!(context.reflect_request(&payload()).is_none());
        assert!(context.reflect_response(&payload()).is_none());
    }

    #[test]
    fn malformed_request_is_invalid_argument() {
        let payload = malformed();
        let result = context().reflect_request(&payload);
        assert_eq!(code(result), ErrorCode::InvalidArgument);
    }

    #[test]
    fn malformed_response_is_internal() {
        let payload = malformed();
        let result = context().reflect_response(&payload);
        assert_eq!(code(result), ErrorCode::Internal);
    }

    #[test]
    fn payload_viewed_as_another_type_is_internal() {
        use buffa_types::google::protobuf::__buffa::view::TimestampView;

        let payload = payload();
        payload.cached_view::<TimestampView<'static>>().unwrap();
        assert_eq!(
            code(context().reflect_request(&payload)),
            ErrorCode::Internal
        );
    }

    #[test]
    fn compared_by_message_name() {
        assert_eq!(MessageType::of::<Duration>(), MessageType::of::<Duration>());
        assert_ne!(
            MessageType::of::<Duration>(),
            MessageType::of::<Timestamp>()
        );
    }
}
