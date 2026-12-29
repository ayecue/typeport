use std::collections::BTreeSet;

use serde_json::Value;

pub const REQUIREMENTS: [&str; 10] = [
    "responses",
    "streams",
    "cancellation",
    "timeouts",
    "migration",
    "handshake",
    "security",
    "limits",
    "health-check",
    "fragments",
];

const RESPONSE_FRAMES: [&str; 5] = [
    "ResponseEnd",
    "ResponseStart",
    "ResponseItem",
    "ResponseItems",
    "ResponseCredit",
];
const STREAM_FRAMES: [&str; 8] = [
    "MessageItem",
    "MessageItems",
    "MessageEnd",
    "MessageCredit",
    "ResponseStart",
    "ResponseItem",
    "ResponseItems",
    "ResponseCredit",
];
const REJECTION_FIELDS: [&str; 3] = ["id", "rejected", "violation"];

pub struct RequirementCollector;

impl RequirementCollector {
    pub fn collect(scenario: &Value) -> Vec<&'static str> {
        let mut requirements = BTreeSet::new();
        let steps = scenario["steps"].as_array().map_or(&[][..], Vec::as_slice);
        let mut sent_frames = Vec::new();
        let mut received_frames = Vec::new();

        for step in steps {
            if let Some(batch) = step.get("receive") {
                received_frames.extend(Self::collect_frames(batch));
            }

            if let Some(expectation) = step.get("expect") {
                for batch in expectation["sent"]
                    .as_array()
                    .map_or(&[][..], Vec::as_slice)
                {
                    sent_frames.extend(Self::collect_frames(batch));
                }

                if expectation.get("settled").is_some() {
                    requirements.insert("responses");
                }
            }

            for (key, requirement) in [
                ("take", "streams"),
                ("item", "streams"),
                ("end", "streams"),
                ("drop", "cancellation"),
                ("wait", "timeouts"),
                ("check", "health-check"),
            ] {
                if step.get(key).is_some() {
                    requirements.insert(requirement);
                }
            }
        }

        for (kind, _) in sent_frames.iter().chain(&received_frames) {
            if STREAM_FRAMES.contains(kind) {
                requirements.insert("streams");
            }

            if RESPONSE_FRAMES.contains(kind) {
                requirements.insert("responses");
            }

            match *kind {
                "Cancel" => {
                    requirements.insert("cancellation");
                }
                "Fragment" => {
                    requirements.insert("fragments");
                }
                _ => {}
            }
        }

        for (kind, frame) in &sent_frames {
            let declared_failure = *kind == "Failure"
                && frame.as_object().is_some_and(|fields| {
                    fields
                        .keys()
                        .any(|key| !REJECTION_FIELDS.contains(&key.as_str()))
                });
            let awaits_response = *kind == "Message" && frame.get("id").is_some();

            if declared_failure || awaits_response {
                requirements.insert("responses");
            }
        }

        for (option, requirement) in [
            ("streamWindow", "streams"),
            ("security", "security"),
            ("limits", "limits"),
        ] {
            if scenario.get(option).is_some() {
                requirements.insert(requirement);
            }
        }

        if scenario["major"] == 2 {
            requirements.insert("migration");
        }

        if scenario["protocol"] == "login" {
            requirements.insert("handshake");
        }

        if scenario["healthCheck"] == true {
            requirements.insert("health-check");
        }

        REQUIREMENTS
            .into_iter()
            .filter(|requirement| requirements.contains(requirement))
            .collect()
    }

    fn collect_frames(batch: &Value) -> Vec<(&str, &Value)> {
        let mut frame_entries = Vec::new();

        for frame in batch["frames"].as_array().map_or(&[][..], Vec::as_slice) {
            for (kind, value) in frame.as_object().into_iter().flatten() {
                frame_entries.push((kind.as_str(), value));
                if kind == "Fragment" {
                    for (inner, value) in value["of"].as_object().into_iter().flatten() {
                        frame_entries.push((inner.as_str(), value));
                    }
                }
            }
        }

        frame_entries
    }
}
