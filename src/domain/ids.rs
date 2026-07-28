use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! engine_id {
    ($name:ident) => {
        #[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Option<Self> {
                let value = value.into();
                (!value.trim().is_empty()).then_some(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }

            pub fn display_short(&self) -> &str {
                self.0.get(..12).unwrap_or(&self.0)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(formatter)
            }
        }
    };
}

engine_id!(ContainerId);
engine_id!(ImageId);
engine_id!(NetworkId);
engine_id!(VolumeName);

#[cfg(test)]
mod tests {
    use super::ContainerId;

    #[test]
    fn identity_is_never_shortened() {
        let id = ContainerId::new("0123456789abcdef").expect("non-empty ID");
        assert_eq!(id.as_str(), "0123456789abcdef");
        assert_eq!(id.display_short(), "0123456789ab");
    }

    #[test]
    fn blank_id_is_rejected() {
        assert!(ContainerId::new("  ").is_none());
    }
}
