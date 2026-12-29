use crate::ConnectionId;

#[test]
fn should_reject_zero_and_convert_optional_ids_without_collision() {
    assert_eq!(ConnectionId::new(0), None);
    assert_eq!(ConnectionId::to_u32(None), 0);
    assert_eq!(size_of::<Option<ConnectionId>>(), size_of::<u32>());

    for value in [1, 2, 65_536, u32::MAX] {
        let id = ConnectionId::new(value).expect("non-zero id");

        assert_eq!(id.value(), value);
        assert_eq!(ConnectionId::to_u32(Some(id)), value);
        assert_eq!(id.to_string(), value.to_string());
    }
}

#[test]
fn should_distinguish_first_and_distinct_connection_ids() {
    let first = ConnectionId::new(1).unwrap();
    let second = ConnectionId::new(2).unwrap();

    assert_eq!(ConnectionId::FIRST, first);
    assert_ne!(first, second);
    assert_eq!(ConnectionId::new(u32::MAX).unwrap().value(), u32::MAX);
}
