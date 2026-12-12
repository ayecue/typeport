use std::cell::RefCell;
use std::rc::Rc;

pub fn create_recorder<T: 'static>() -> (Rc<RefCell<Vec<T>>>, impl Fn(T) + Clone + 'static) {
    let values = Rc::new(RefCell::new(Vec::new()));
    let record = {
        let values = Rc::clone(&values);

        move |value| values.borrow_mut().push(value)
    };

    (values, record)
}
