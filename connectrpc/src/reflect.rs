//! Reading request and response messages through buffa reflection, with the
//! `reflect` feature.

#[cfg(feature = "reflect")]
pub use buffa_descriptor::reflect::ReflectCow;
#[cfg(feature = "reflect")]
use buffa_descriptor::reflect::Reflectable;

#[cfg(feature = "reflect")]
use crate::codec::{JsonDeserialize, JsonSerialize};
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
    reflect: for<'a> fn(&'a Payload) -> Result<ReflectCow<'a>, ConnectError>,
}

impl MessageType {
    /// The message type `M`.
    #[cfg(feature = "reflect")]
    #[must_use]
    pub const fn of<M>() -> Self
    where
        M: buffa::Message
            + buffa::MessageName
            + JsonSerialize
            + JsonDeserialize
            + Reflectable
            + 'static,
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
    pub(crate) fn reflect<'a>(&self, payload: &'a Payload) -> Result<ReflectCow<'a>, ConnectError> {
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

/// Decodes `payload` as `M`, caching the result, and returns its reflection.
#[cfg(feature = "reflect")]
fn reflect_as<M>(payload: &Payload) -> Result<ReflectCow<'_>, ConnectError>
where
    M: buffa::Message + JsonDeserialize + JsonSerialize + Reflectable + 'static,
{
    payload.message::<M>().map(Reflectable::reflect)
}

#[cfg(all(test, feature = "reflect"))]
mod tests {
    use buffa::Message as _;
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
        // The decoded message is cached for owned-message handlers.
        assert_eq!(payload.message::<Duration>().unwrap().seconds, 5);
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
    fn payload_decoded_as_another_type_is_internal() {
        let payload = payload();
        payload.message::<Timestamp>().unwrap();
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
