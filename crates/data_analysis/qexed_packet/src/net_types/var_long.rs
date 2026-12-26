#[derive(Debug, PartialEq, Clone)]
// VarInt 结构体定义
pub struct VarLong(pub i64);
impl Default for VarLong {
    fn default() -> Self {
        Self(Default::default())
    }
}
impl std::fmt::Display for VarLong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", &self.0)
    }
}

#[cfg(test)]
mod test {
    use crate::net_types::var_long::VarLong;

    #[test]
    fn test_display_and_debug() {
        assert_eq!(format!("{}", VarLong(123)), "123");
        assert_eq!(format!("{:?}", VarLong(123)), "VarLong(123)");
        assert_eq!(format!("{}", 123), "123");
    }
}
