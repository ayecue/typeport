use typecast_binary_layout::Bit;

pub const fn create_bit(unit: usize, mask: u16) -> Bit {
    Bit { unit, mask }
}

pub const OLDER_SOURCE: &str = "use core 1.0; protocol P = \"p\" { open Login; client C {} provider D { message Sum { a: u8 } -> u8 } } struct Login { user: string }";
