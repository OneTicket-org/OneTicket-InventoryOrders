#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Email(String);

impl Email {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Email {
    type Error = String;

    fn try_from(address: String) -> Result<Email, String> {
        if address.chars().count() > 254 {
            return Err("must have at most 254 characters".to_string());
        }
        if address.chars().any(char::is_whitespace) {
            return Err("must not contain spaces".to_string());
        }
        let Some((local, domain)) = address.split_once('@') else {
            return Err("must have one @, with a name before it".to_string());
        };
        if local.is_empty() || domain.contains('@') {
            return Err("must have one @, with a name before it".to_string());
        }
        if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
            return Err(
                "must have a domain with a dot after the @, such as example.test".to_string(),
            );
        }
        Ok(Email(address.to_lowercase()))
    }
}
