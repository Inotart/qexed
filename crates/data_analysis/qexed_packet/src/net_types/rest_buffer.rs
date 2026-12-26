#[derive(Debug, Default, PartialEq, Clone)]
pub struct RestBuffer(pub Vec<u8>);
#[cfg(test)]
mod test {
    use crate::net_types::rest_buffer::RestBuffer;

    #[test]
    fn test_display_and_debug() {
        assert_eq!(format!("{:?}", RestBuffer(vec![1, 2, 3])), "RestBuffer([1, 2, 3])");
        assert_eq!(format!("{:?}", vec![1, 2, 3]), "[1, 2, 3]");
    }
}
