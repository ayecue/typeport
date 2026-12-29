use std::cell::Cell;

use typecast_core::{Append, StringLayout};

use crate::support::TestCodec;

#[test]
fn should_append_bytes_up_to_the_limit_and_record_the_attempted_total_on_overflow() {
    let mut bytes = vec![0xaa];
    let mut overflow = 0;

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 4, &mut overflow);

        output.write_raw(&[1, 2, 3]);
        assert_eq!(output.minor(), 7);
    }

    assert_eq!(bytes, [0xaa, 1, 2, 3]);
    assert_eq!(overflow, 0);

    {
        let mut output = Append::new(&mut bytes, 4, &mut overflow, 7, &StringLayout::Utf8);

        output.write_byte(4);
    }

    assert_eq!(bytes, [0xaa, 1, 2, 3]);
    assert_eq!(overflow, 5);
}

#[test]
fn should_keep_counting_overflow_for_every_later_write_once_exceeded() {
    let mut bytes = Vec::new();
    let mut overflow = 0;

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 2, &mut overflow);

        output.write_raw(&[1, 2, 3]);
        output.write_byte(4);
        output.write_raw(&[5, 6, 7]);
    }

    assert_eq!(bytes, []);
    assert_eq!(overflow, 7);
}

#[test]
fn should_block_even_empty_writes_when_the_overflow_counter_is_already_nonzero() {
    let mut bytes = vec![1];
    let mut overflow = 4;

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 100, &mut overflow);

        output.write_raw(&[]);
        output.write_raw(&[2, 3]);
        output.write_byte(5);
    }

    assert_eq!(bytes, [1]);
    assert_eq!(overflow, 7);
}

#[test]
fn should_treat_a_prefilled_buffer_beyond_the_limit_as_full() {
    let mut bytes = vec![1, 2, 3];
    let mut overflow = 0;

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 2, &mut overflow);

        output.write_raw(&[]);
    }

    assert_eq!(overflow, 0);

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 2, &mut overflow);

        output.write_byte(4);
    }

    assert_eq!(bytes, [1, 2, 3]);
    assert_eq!(overflow, 4);
}

#[test]
fn should_write_zeroes_and_expose_only_the_new_slice_for_editing() {
    let mut bytes = vec![9];
    let mut overflow = 0;

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 4, &mut overflow);
        let slice = output.write_zeroes(3).expect("three zeroes fit");

        assert_eq!(slice, [0, 0, 0]);
        slice.copy_from_slice(&[7, 8, 9]);
    }

    assert_eq!(bytes, [9, 7, 8, 9]);
    assert_eq!(overflow, 0);
}

#[test]
fn should_refuse_zeroes_that_exceed_the_limit_without_touching_existing_bytes() {
    let mut bytes = vec![1, 2];
    let mut overflow = 0;

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 3, &mut overflow);

        assert!(output.write_zeroes(2).is_none());
        assert!(output.write_zeroes(0).is_none());
    }

    assert_eq!(bytes, [1, 2]);
    assert_eq!(overflow, 4);
}

#[test]
fn should_append_exact_iter_items_and_leave_excess_items_unread() {
    let mut bytes = vec![10];
    let mut overflow = 0;
    let mut source = [1, 2, 3, 4, 5].into_iter();

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 5, &mut overflow);

        assert!(output.write_iter(3, &mut source));
    }

    assert_eq!(bytes, [10, 1, 2, 3]);
    assert_eq!(source.next(), Some(4));
    assert_eq!(overflow, 0);
}

#[test]
fn should_roll_back_partial_iter_items_when_the_iterator_ends_early() {
    let mut bytes = vec![10, 11];
    let mut overflow = 0;
    let mut source = [1, 2].into_iter();

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 10, &mut overflow);

        assert!(!output.write_iter(4, &mut source));
    }

    assert_eq!(bytes, [10, 11]);
    assert_eq!(source.next(), None);
    assert_eq!(overflow, 0);

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 10, &mut overflow);

        output.write_byte(12);
    }

    assert_eq!(bytes, [10, 11, 12]);
}

#[test]
fn should_refuse_an_over_limit_iter_length_without_reading_the_iterator() {
    let reads = Cell::new(0);
    let mut bytes = Vec::new();
    let mut overflow = 0;

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 2, &mut overflow);
        let source = (0_u8..).inspect(|_| reads.set(reads.get() + 1));

        assert!(!output.write_iter(3, source));
    }

    assert_eq!(reads.get(), 0);
    assert_eq!(overflow, 3);
}

#[test]
fn should_accept_an_empty_iter_when_room_remains_and_refuse_it_after_overflow() {
    let mut bytes = Vec::new();
    let mut overflow = 0;

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 2, &mut overflow);

        assert!(output.write_iter(0, std::iter::empty()));
        assert!(!output.write_iter(3, std::iter::empty()));
        assert!(!output.write_iter(0, std::iter::empty()));
    }

    assert_eq!(bytes, []);
    assert_eq!(overflow, 3);
}

#[test]
fn should_saturate_the_overflow_counter_instead_of_wrapping() {
    let mut bytes = Vec::new();
    let mut overflow = usize::MAX - 1;

    {
        let mut output = TestCodec::append_buffer(&mut bytes, usize::MAX, &mut overflow);

        output.write_raw(&[1, 2, 3]);
    }

    assert_eq!(overflow, usize::MAX);
}

#[test]
fn should_share_limit_and_overflow_with_a_reborrow_while_overriding_minor_and_layout() {
    let mut bytes = Vec::new();
    let mut overflow = 0;

    {
        let mut output = TestCodec::append_buffer(&mut bytes, 4, &mut overflow);

        {
            let mut child = output.reborrow(12, &StringLayout::Utf16Le);

            assert_eq!(child.minor(), 12);
            assert!(matches!(child.layout(), StringLayout::Utf16Le));
            child.write_raw(&[1, 2, 3]);
            child.write_raw(&[4, 5]);
        }

        assert_eq!(output.minor(), 7);
        assert!(matches!(output.layout(), StringLayout::Utf8));
        output.write_byte(6);
    }

    assert_eq!(bytes, [1, 2, 3]);
    assert_eq!(overflow, 6);
}
