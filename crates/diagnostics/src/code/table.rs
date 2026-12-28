//! The code table: the LLD's "Diagnostic codes" section plus D137 and D139.
//! Codes are listed in numeric order; a new code takes the next free number in its range.

use super::Code;
use crate::Severity;

/// Declares one associated const per code, documented with its title, and [`Code::ALL`].
macro_rules! code_table {
    ($($name:ident = $number:literal, $severity:ident, $title:literal;)*) => {
        impl Code {
            $(
                #[doc = $title]
                pub const $name: Self = Self { number: $number, severity: Severity::$severity, title: $title };
            )*

            /// Every code, in numeric order.
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];
        }
    };
}

code_table! {
    // V1xxx: syntax
    V1001 = 1001, Error, "File is not valid YAML or JSON";
    V1002 = 1002, Error, "YAML structure error (indentation, a mapping expected)";
    V1003 = 1003, Error, "`syntaxVersion` newer than this Vibranium, or missing";
    V1004 = 1004, Error, "Unknown key";
    V1005 = 1005, Error, "Required key missing";
    V1006 = 1006, Error, "Duplicate key in a map";
    V1007 = 1007, Error, "YAML alias or anchor not supported";
    V1008 = 1008, Error, "YAML tag not supported";
    V1009 = 1009, Error, "Map key is not text";
    V1010 = 1010, Error, "More than one YAML document in a file";
    V1011 = 1011, Error, "Nesting deeper than 128 levels";
    V1012 = 1012, Error, "File cannot be read (permissions, not UTF-8, outside the project, bad name)";
    V1013 = 1013, Error, "Hook file is not valid TypeScript or JavaScript";
    V1014 = 1014, Error, "GraphQL document does not parse";
    V1015 = 1015, Error, "GraphQL schema file is neither SDL nor an introspection result";
    V1016 = 1016, Error, "Client certificate given two ways, or not at all";
    V1017 = 1017, Error, "Not a host pattern";
    V1018 = 1018, Error, "A `.proto` file does not compile";
    V1019 = 1019, Error, "Renamed or moved key";
    // V2xxx: references and types
    V2001 = 2001, Error, "Duplicate ID";
    V2002 = 2002, Error, "Unknown auth, profile, dataset or generator";
    V2003 = 2003, Error, "Unknown api or test";
    V2004 = 2004, Error, "`$file`, spec or snapshot reference not found";
    V2005 = 2005, Error, "Hook export not found";
    V2006 = 2006, Error, "Reserved ID";
    V2008 = 2008, Error, "Hook import not allowed";
    V2009 = 2009, Error, "`operationName` does not pick one query or mutation";
    V2011 = 2011, Error, "A client certificate, key or trusted root file cannot be read";
    V2012 = 2012, Error, "A client certificate, key or trusted root does not load";
    V2101 = 2101, Error, "Var used but never set for some profile";
    V2102 = 2102, Error, "`${item}`, `${example}`, `${iteration}` or `${field}` used outside its block";
    V2103 = 2103, Error, "Unknown example or dataset column";
    V2105 = 2105, Error, "Unknown root, step or part, or one not available at that spot";
    V2106 = 2106, Error, "`${secret.X}` names a secret `.env.schema` does not declare";
    V2107 = 2107, Error, "`${env.X}` names a secret declared in `.env.schema`";
    V2108 = 2108, Error, "GraphQL variable missing from `variables`";
    V2109 = 2109, Warning, "Variable the operation does not declare";
    V2201 = 2201, Error, "Exactly one of `call` or `steps` needed";
    V2205 = 2205, Error, "Cycle through `test:` reuse";
    V2210 = 2210, Error, "Shared action saves values but has no `id`";
    V2211 = 2211, Error, "A key that works only beside another one that is missing";
    V2212 = 2212, Error, "A `command:` step's `dir` leaves the project";
    V2213 = 2213, Error, "A key that does not apply where it is written";
    V2214 = 2214, Error, "Two keys that exclude each other";
    V2215 = 2215, Error, "An action `id` equals a var name in scope";
    V2216 = 2216, Error, "Matcher and literal keys in one map";
    V2217 = 2217, Error, "A matcher inside a literal object";
    V2218 = 2218, Error, "A score entry's value is out of range";
    V2219 = 2219, Error, "A model score's api cannot serve it";
    V2220 = 2220, Error, "A rubric is unknown, malformed or ambiguous";
    V2221 = 2221, Error, "`prompt` is read outside a model score's api";
    V2222 = 2222, Error, "A summary value does not fit its test";
    V2223 = 2223, Error, "A matrix or baseline does not fit";
    V2224 = 2224, Error, "A `loop` or `tools` entry does not fit its call";
    V2225 = 2225, Error, "`paraphrase` is written where no call's request is rendered";
    V2301 = 2301, Error, "Invalid duration, size or rate";
    V2302 = 2302, Error, "Wrong value type";
    V2303 = 2303, Error, "Invalid status code or class, or an empty status map or list";
    V2304 = 2304, Error, "Pipe or path cannot apply to that value's type";
    V2305 = 2305, Error, "Template or CEL does not parse";
    V2306 = 2306, Error, "Matcher argument invalid";
    V2308 = 2308, Error, "Unknown pipe or wrong pipe arguments";
    V2309 = 2309, Error, "fromRegExp pattern not supported";
    V2310 = 2310, Error, "Invalid HTTP header name";
    V2311 = 2311, Error, "Redact pattern does not compile";
    V2312 = 2312, Error, "`body.schema` is not a valid JSON Schema";
    V2313 = 2313, Error, "`reports.dir` in the project config leaves the project";
    V2314 = 2314, Error, "GraphQL document does not fit the schema";
    V2315 = 2315, Error, "GraphQL variable value does not fit its type";
    V2316 = 2316, Error, "An AWS signing `region` or `service` is not a scope name";
    V2317 = 2317, Error, "A schedule's `cron` is not five cron fields";
    V2318 = 2318, Error, "A `clientAssertion` is set beside a `clientSecret`";
    V2319 = 2319, Error, "Unknown gRPC service or rpc";
    V2320 = 2320, Error, "A gRPC request field does not fit its message";
    V2321 = 2321, Error, "An `exchange` does not fit the rpc's streaming kind";
    V2322 = 2322, Error, "A JWT's `headers` set `alg`";
    V2323 = 2323, Error, "A schedule's `id` is not a camelCase word of at most 55 characters";
    V2324 = 2324, Warning, "A recorded response names a file or api the project lacks";
    V2325 = 2325, Error, "A `callback:` function outside an SDK overlay";
    V2326 = 2326, Error, "A plugin type's block does not fit its plugin's schema";
    V2327 = 2327, Error, "A plugin block or score entry names a secret its plugin cannot be sent";
    V2328 = 2328, Error, "A score entry does not fit its plugin scorer's schema";
    V2329 = 2329, Error, "A token source gives no token";
    V2330 = 2330, Error, "Auths take tokens from each other in a loop";
    // V3xxx: lifecycle
    V3101 = 3101, Error, "No profile defined, or no active profile for this run";
    V3102 = 3102, Error, "More than one default profile";
    V3103 = 3103, Error, "`skip` without a reason";
    V3104 = 3104, Warning, "Skip expired; the test runs again";
    V3105 = 3105, Error, "`allowFailure` without a reason";
    V3107 = 3107, Warning, "A client certificate expires within 30 days";
    V3108 = 3108, Warning, "A client certificate has expired or is not valid yet";
    V3201 = 3201, Warning, "`PUT`, `PATCH` or `DELETE` uses a shared value from `beforeRun` or `beforeAll`";
    V3202 = 3202, Warning, "`cache` on a per-test action";
    V3203 = 3203, Warning, "Call to a `deprecated` api";
    V3204 = 3204, Warning, "Unquoted value that YAML cut at `  # ` (a comment)";
    V3209 = 3209, Warning, "A check reads a GraphQL field the document does not select";
    V3210 = 3210, Warning, "An HS* signing secret is shorter than its hash";
    // V4xxx: conventions
    V4001 = 4001, Warning, "Test or step ID breaks the convention";
    V4002 = 4002, Warning, "Api ID breaks the convention";
    V4003 = 4003, Warning, "File name breaks the convention";
    V4004 = 4004, Warning, "Tag or profile ID breaks the convention";
    V4005 = 4005, Warning, "`baseUrl` ends in `/`, or a `path` does not start with one";
    V4006 = 4006, Warning, "A `path` holds a `{name}` placeholder";
    V4007 = 4007, Warning, "A value in a `path` ends in the `urlEncode` pipe, which a run applies already";
    V4008 = 4008, Warning, "`allowFailure` expired; a failure fails the run again";
    V4009 = 4009, Warning, "A sensitive header in `source.headers` has a literal value";
    V4010 = 4010, Warning, "GraphQL operation has no name";
    V4012 = 4012, Warning, "A client key file can be read by other users";
    V4013 = 4013, Warning, "A client key or passphrase is written in the config";
    V4014 = 4014, Warning, "An AWS secret access key or session token is written in the config";
    V4015 = 4015, Warning, "A JWT signing key is written in the config";
    V4016 = 4016, Warning, "A path starts with `$`";
    V4017 = 4017, Warning, "A save shadows a later call's api default";
    V4018 = 4018, Warning, "A `VIB_*` environment variable is set; the prefix is now `VC_`";
    V4019 = 4019, Warning, "An example column is hidden by a test var";
    V4020 = 4020, Warning, "A `VC_*` environment variable is set that vc does not read";
    V4021 = 4021, Warning, "A config tag or selector matches no test";
    V4022 = 4022, Warning, "An `ai.price` names a model with no price";
    V4023 = 4023, Warning, "An `http` api with an `ai` block asks for a streamed answer";
    V4024 = 4024, Warning, "A score's `threshold` beside `weight: 0` gates nothing";
    V4025 = 4025, Warning, "A judge grades with the model it judges";
    V4026 = 4026, Warning, "A reducer needs repeated samples the test does not take";
    V4027 = 4027, Warning, "A loop's setup cannot do what it says";
    V4028 = 4028, Warning, "A tag names an id its namespace does not have";
    // V5xxx: run time
    V5101 = 5101, Error, "Expectation failed";
    V5102 = 5102, Error, "CEL check false";
    V5103 = 5103, Error, "Custom check failed or threw";
    V5104 = 5104, Error, "Timeout";
    V5105 = 5105, Error, "Transport error";
    V5106 = 5106, Error, "A lifecycle action this test needs failed";
    V5107 = 5107, Warning, "Cleanup failed";
    V5108 = 5108, Warning, "A dynamically saved value is used but not declared in `saves`";
    V5109 = 5109, Error, "A value declared in `saves` was not saved";
    V5110 = 5110, Error, "Command exited non-zero";
    V5111 = 5111, Error, "Template failed to render at run time";
    V5112 = 5112, Error, "Dataset row missing a column";
    V5113 = 5113, Warning, "No cache key: the cross-run cache is off";
    V5114 = 5114, Error, "Credentials could not be obtained";
    V5115 = 5115, Error, "Hook threw or returned a value that is not JSON";
    V5116 = 5116, Error, "Hook ran past its time or memory budget";
    V5117 = 5117, Warning, "An alert could not be sent";
    V5118 = 5118, Error, "A plugin failed, ran past its deadline or asked for what it was not granted";
    V5119 = 5119, Error, "A plugin cannot be confined to its permissions";
    V5120 = 5120, Warning, "A run cannot use a plugin in the config";
    V5121 = 5121, Warning, "The project's report folder leads outside the project";
    V5122 = 5122, Error, "No Vibranium SDK in the project for `vc build`";
    V5123 = 5123, Error, "An `expect.errors` check failed";
    V5124 = 5124, Error, "The response is not a GraphQL or gRPC response";
    V5125 = 5125, Error, "A client certificate or trusted root cannot be read";
    V5126 = 5126, Error, "A client certificate's parts do not fit together";
    V5127 = 5127, Error, "The server refused the client certificate";
    V5130 = 5130, Error, "A `receive` was not met before the stream ended or the time ran out";
    V5131 = 5131, Error, "The stream did not open";
    V5132 = 5132, Error, "A client's report folder is not inside the project";
    V5133 = 5133, Error, "A signing key cannot be read or does not fit its algorithm";
    V5134 = 5134, Error, "The server did not agree to HTTP/2, which gRPC needs";
    V5135 = 5135, Error, "A gRPC call does not fit the descriptors the server reflected";
    V5136 = 5136, Error, "The server does not support gRPC reflection";
    V5137 = 5137, Error, "A request to `vc mock` does not fit its api";
    V5138 = 5138, Error, "`vc mock --record` cannot reach the real service";
    V5139 = 5139, Error, "A JSON-RPC answer is an error, or is not a JSON-RPC answer";
    V5140 = 5140, Error, "A `command:` step's folder is not inside the project";
    V5141 = 5141, Error, "A plugin's `executor/send` answer is not a response";
    V5142 = 5142, Error, "A plugin call holds a secret its plugin is not sent";
    V5143 = 5143, Error, "An `ai` api's response does not fit its format";
    V5144 = 5144, Warning, "An `ai` api's answer has no price, so its cost is null";
    V5145 = 5145, Error, "A gating score is below its threshold";
    V5146 = 5146, Error, "A gating score could not be computed";
    V5147 = 5147, Warning, "A score is unknown";
    V5148 = 5148, Warning, "The run's judge budget is spent";
    V5149 = 5149, Warning, "A judge asked for logprobs answered without them";
    V5150 = 5150, Error, "A summary gate failed";
    V5151 = 5151, Error, "A summary gate could not be computed";
    V5152 = 5152, Warning, "A summary left samples out or was not judged";
    V5153 = 5153, Error, "The loop stopped at `max` with the model still calling tools";
    V5154 = 5154, Warning, "The model's tool call got an error result";
    V5155 = 5155, Warning, "A tool's result could not be made";
    V5156 = 5156, Error, "The conversation could not go on";
    V5157 = 5157, Error, "A scorer plugin's answer is not a score";
    V5158 = 5158, Error, "A format plugin's answer is not an answer";
    V5159 = 5159, Error, "A paraphrase could not be made";
}
