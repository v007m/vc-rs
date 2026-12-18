//! The built-in pipes (LLD "Rendering", syntax reference "Converting types with pipes").

use crate::{
    ArgType, PipeDef, PipeSignature, ValueType, asked_pipes, choices, pipe_fns as run, pipe_fns_text as words,
};

const NONE: &[ArgType] = &[];

const fn pipe(input: ValueType, output: ValueType, apply: run::PipeFn) -> PipeDef {
    PipeDef::new(PipeSignature::new(input, output, NONE), apply)
}

/// Each built-in pipe's name, signature and run-time function.
pub const BUILTIN: &[(&str, PipeDef)] = &[
    ("number", pipe(ValueType::TextOrNumber, ValueType::Number, run::number)),
    ("int", pipe(ValueType::TextOrNumber, ValueType::Number, run::int)),
    ("bool", pipe(ValueType::TextOrBool, ValueType::Bool, run::bool)),
    ("string", pipe(ValueType::Any, ValueType::Text, run::string)),
    ("fromJson", pipe(ValueType::Text, ValueType::Any, run::json)),
    ("toJson", pipe(ValueType::Any, ValueType::Text, run::json_string)),
    ("toBase64", pipe(ValueType::Text, ValueType::Text, run::base64)),
    ("fromBase64", pipe(ValueType::Text, ValueType::Text, run::from_base64)),
    ("lower", pipe(ValueType::Text, ValueType::Text, run::lower)),
    ("upper", pipe(ValueType::Text, ValueType::Text, run::upper)),
    ("trim", pipe(ValueType::Text, ValueType::Text, run::trim)),
    ("urlEncode", pipe(ValueType::Text, ValueType::Text, run::url_encode)),
    ("urlDecode", pipe(ValueType::Text, ValueType::Text, run::url_decode)),
    (
        "default",
        PipeDef::new(PipeSignature::new(ValueType::Any, ValueType::Any, &[ArgType::Any]), run::default)
            .taking_missing(),
    ),
    ("random", pipe(ValueType::List, ValueType::Any, run::random).drawing()),
    ("shuffle", pipe(ValueType::List, ValueType::List, run::shuffle).drawing()),
    ("take", PipeDef::new(PipeSignature::new(ValueType::List, ValueType::List, &[ArgType::Count]), run::take)),
    ("rot13", pipe(ValueType::Text, ValueType::Text, words::rot13)),
    ("leet", pipe(ValueType::Text, ValueType::Text, words::leet)),
    ("shuffleChoices", pipe(ValueType::Object, ValueType::Object, choices::shuffle_choices)),
    (
        "paraphrase",
        PipeDef::new(
            PipeSignature::new(ValueType::Text, ValueType::Text, &[ArgType::Text, ArgType::Variant]),
            asked_pipes::paraphrase,
        )
        .asking(),
    ),
];

/// Old pipe names, each still run as its new name and reported as V1019 (D870).
pub const RENAMED: &[(&str, &str)] = &[("json", "fromJson"), ("jsonString", "toJson"), ("base64", "toBase64")];
