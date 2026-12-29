//! The explain pages, `crates/diagnostics/explain/<code>.md`, built into the binary so
//! `vc explain V2003` works anywhere (D88, D180).

use super::Code;

/// Declares [`PAGES`]: each listed code with its page.
macro_rules! pages {
    ($($code:ident),* $(,)?) => {
        /// Every code that has an explain page, with the page's Markdown.
        const PAGES: &[(Code, &str)] =
            &[$((Code::$code, include_str!(concat!("../../explain/", stringify!($code), ".md"))),)*];
    };
}

pages! {
    V1001, V1002, V1003, V1004, V1005, V1006, V1007, V1008, V1009, V1010, V1011, V1012, V1013, V1014, V1015,
    V1016, V1017, V1018, V1019,
    V2001, V2002, V2003, V2004, V2005, V2006, V2008, V2009, V2011, V2012, V2101, V2102, V2103, V2105, V2106, V2107, V2108,
    V2109, V2201, V2205, V2210, V2211, V2212, V2213, V2214, V2215, V2216, V2217, V2218, V2219, V2220, V2221, V2222, V2223, V2224, V2225, V2301, V2302, V2303, V2304, V2305, V2306, V2308, V2309, V2310, V2311,
    V2312, V2313, V2314, V2315, V2316, V2317, V2318, V2319, V2320, V2321, V2322, V2323,
    V2324, V2325, V2326, V2327, V2328, V2329, V2330,
    V3101, V3102, V3103, V3104, V3105, V3107, V3108, V3201, V3202, V3203, V3204,
    V3209, V3210,
    V4001, V4002, V4003, V4004, V4005, V4006, V4007, V4008, V4009, V4010, V4012, V4013, V4014, V4015, V4016, V4017, V4018, V4019, V4020, V4021, V4022, V4023, V4024, V4025, V4026, V4027, V4028,
    V5101, V5102, V5103, V5104, V5105, V5106, V5107, V5108, V5109, V5110, V5111, V5112, V5113, V5114,
    V5115, V5116, V5117, V5118, V5119, V5120, V5121, V5122, V5123, V5124, V5125, V5126, V5127,
    V5130, V5131, V5132, V5133, V5134, V5135, V5136, V5137, V5138, V5139, V5140, V5141, V5142, V5143, V5144,
    V5145, V5146, V5147, V5148, V5149, V5150, V5151, V5152, V5153, V5154, V5155, V5156,
    V5157, V5158, V5159,
}

/// How far a page's example lines are indented in the plain-text rendering.
const INDENT: &str = "    ";

impl Code {
    /// The code's explain page as Markdown: a `# <code>: <title>` line, a paragraph, and a
    /// `## Wrong` and a `## Right` example. `None` for a code whose page is still to come.
    #[must_use]
    pub fn explanation(self) -> Option<&'static str> {
        PAGES.iter().find(|(code, _)| *code == self).map(|(_, page)| *page)
    }

    /// The explain page as plain text for a terminal: headings without their `#`s, examples
    /// indented without their fences. A code with no page gets its title line alone.
    #[must_use]
    pub fn explain(self) -> String {
        let Some(page) = self.explanation() else {
            return format!("{self}: {}\n", self.title());
        };
        let mut text = String::new();
        let mut fenced = false;
        for line in page.lines() {
            if line.starts_with("```") {
                fenced = !fenced;
            } else if fenced {
                text.push_str(INDENT);
                text.push_str(line);
                text.push('\n');
            } else {
                text.push_str(line.trim_start_matches('#').trim_start());
                text.push('\n');
            }
        }
        text
    }
}
