use crate::{OriginPolicy, ProviderOptions};

#[test]
fn should_chain_provider_option_builders_without_resetting_other_fields() {
    let options = ProviderOptions::default();

    assert_eq!(options.path, "/duplex");
    assert_eq!(options.origin, OriginPolicy::SameHost);
    assert_eq!(options.max_connections, None);
    assert!(options.nodelay);

    let configured = options
        .clone()
        .with_path("/live/ws")
        .with_origin(OriginPolicy::Any)
        .with_max_connections(0)
        .with_nodelay(false);

    assert_eq!(configured.path, "/live/ws");
    assert_eq!(configured.origin, OriginPolicy::Any);
    assert_eq!(configured.max_connections, Some(0));
    assert!(!configured.nodelay);
    assert_eq!(configured.limits, options.limits);
    assert_eq!(options.path, "/duplex");
}
