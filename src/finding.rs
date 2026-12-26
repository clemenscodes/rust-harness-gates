use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub gate: String,
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl Finding {
    pub fn at(gate: &str, path: &str, (line, column): (usize, usize), message: String) -> Self {
        let (gate, path) = (gate.to_string(), path.to_string());
        Self { gate, path, line, column, message }
    }

    pub fn of(gate: &str, path: &str, message: String) -> Self {
        Self::at(gate, path, (0, 0), message)
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { gate, path, line, column, message } = self;
        let gate = gate.to_uppercase();
        match line {
            0 => write!(formatter, "[{gate}] {path}: {message}"),
            _ => write!(formatter, "[{gate}] {path}:{line}:{column}: {message}"),
        }
    }
}

#[derive(Debug)]
pub struct Fault(String);

impl Fault {
    pub fn at(path: impl fmt::Display) -> impl Fn(&dyn fmt::Display) -> Self {
        move |error| Self(format!("{path}: {error}"))
    }
}

impl From<&str> for Fault {
    fn from(text: &str) -> Self {
        Self(text.to_string())
    }
}

impl From<String> for Fault {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
