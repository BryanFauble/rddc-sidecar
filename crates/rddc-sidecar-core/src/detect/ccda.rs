//! XML: HL7 C-CDA documents. quick-xml does not resolve external entities.

use std::io::{self, BufRead};

use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::{NsReader, XmlVersion};

use super::Detection;
use crate::model::{FileClass, Flag, IdSystem, Modality};

const CDA_NS: &str = "urn:hl7-org:v3";
/// US Realm Header template; extension 2015-08-01 is C-CDA R2.1.
const US_REALM_HEADER: &str = "2.16.840.1.113883.10.20.22.1.1";

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == name)
        .and_then(|a| a.normalized_value(XmlVersion::Implicit1_0).ok().map(|v| v.into_owned()))
}

pub(super) fn detect(r: &mut dyn BufRead) -> io::Result<Detection> {
    let mut reader = NsReader::from_reader(r);
    let mut buf = Vec::new();
    // Local names of open elements in the CDA namespace (others as "").
    let mut path: Vec<String> = Vec::new();
    let mut templates: Vec<(String, Option<String>)> = Vec::new();
    let mut subjects = Vec::new();
    let mut zip = false;
    let mut is_cda = None;
    while let Ok(ev) = reader.read_resolved_event_into(&mut buf) {
        let empty = matches!(ev.1, Event::Empty(_));
        match ev {
            (ns, Event::Start(e)) | (ns, Event::Empty(e)) => {
                let in_cda = matches!(ns, ResolveResult::Bound(n) if n.as_ref() == CDA_NS);
                let local = if in_cda { e.local_name().as_ref().to_string() } else { String::new() };
                if is_cda.is_none() {
                    is_cda = Some(in_cda && local == "ClinicalDocument");
                    if is_cda == Some(false) {
                        break;
                    }
                }
                let depth = path.len();
                if depth == 1 && local == "templateId" {
                    if let Some(root) = attr(&e, "root") {
                        templates.push((root, attr(&e, "extension")));
                    }
                }
                if depth == 3 && local == "id" && path[1] == "recordTarget" && path[2] == "patientRole" {
                    if let Some(ext) = attr(&e, "extension") {
                        let uri = attr(&e, "root").map(|r| format!("urn:oid:{r}"));
                        subjects.push((IdSystem::CcdaRecordTarget, uri, ext));
                    }
                }
                if local == "postalCode" && path.iter().any(|p| p == "recordTarget") {
                    zip = true;
                }
                if !empty {
                    path.push(local);
                }
            }
            (_, Event::End(_)) => {
                let closed = path.pop();
                // Everything detection needs is in the header, before the body.
                if path.len() == 1 && closed.as_deref() == Some("recordTarget") {
                    break;
                }
            }
            (_, Event::Eof) => break,
            _ => {}
        }
        buf.clear();
    }
    if is_cda != Some(true) {
        return Ok(Detection::generic("application/xml"));
    }
    let mut det = Detection::new(FileClass::CcdaDocumentFile, "application/xml", Modality::ClinicalCcda);
    det.ccda_release = templates.iter().find(|(r, _)| r == US_REALM_HEADER).map(|(_, e)| match e.as_deref() {
        Some("2015-08-01") => "2.1".to_string(),
        Some(other) => other.to_string(),
        None => "1.1".to_string(),
    });
    det.template_ids =
        Some(templates.into_iter().map(|(r, e)| e.map_or_else(|| r.clone(), |e| format!("{r}:{e}"))).collect());
    subjects.sort();
    subjects.dedup();
    det.subjects = subjects;
    det.record_count = Some(1);
    det.flags.insert(Flag::ContainsDates);
    det.flags.insert(Flag::ContainsFreeText);
    if zip {
        det.flags.insert(Flag::ContainsZipCodes);
    }
    Ok(det)
}

/// Whether the XML root element is a CDA `ClinicalDocument`.
pub(crate) fn is_clinical_document(r: &mut dyn BufRead) -> bool {
    let mut reader = NsReader::from_reader(r);
    let mut buf = Vec::new();
    loop {
        match reader.read_resolved_event_into(&mut buf) {
            Ok((ns, Event::Start(e))) | Ok((ns, Event::Empty(e))) => {
                return matches!(ns, ResolveResult::Bound(n) if n.as_ref() == CDA_NS)
                    && e.local_name().as_ref() == "ClinicalDocument";
            }
            Ok((_, Event::Eof)) | Err(_) => return false,
            _ => {}
        }
        buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::run;
    use super::*;

    const DOC: &[u8] = br#"<?xml version="1.0"?>
<ClinicalDocument xmlns="urn:hl7-org:v3">
  <templateId root="2.16.840.1.113883.10.20.22.1.1" extension="2015-08-01"/>
  <templateId root="2.16.840.1.113883.10.20.22.1.2" extension="2015-08-01"/>
  <recordTarget><patientRole>
    <id root="2.16.840.1.113883.19.5" extension="P0001"/>
    <addr><postalCode>02139</postalCode></addr>
  </patientRole></recordTarget>
  <component><structuredBody/></component>
</ClinicalDocument>"#;

    #[test]
    fn ccda_header() {
        let d = run("ccda/doc1.xml", DOC);
        assert_eq!(d.class, FileClass::CcdaDocumentFile);
        assert_eq!(d.ccda_release.as_deref(), Some("2.1"));
        assert_eq!(
            d.template_ids.unwrap(),
            vec!["2.16.840.1.113883.10.20.22.1.1:2015-08-01", "2.16.840.1.113883.10.20.22.1.2:2015-08-01"]
        );
        assert_eq!(
            d.subjects,
            vec![(IdSystem::CcdaRecordTarget, Some("urn:oid:2.16.840.1.113883.19.5".into()), "P0001".into())]
        );
        assert!(d.flags.contains(&Flag::ContainsZipCodes));
    }

    #[test]
    fn other_xml_is_generic() {
        let d = run("x.xml", b"<note><to>x</to></note>");
        assert_eq!(d.class, FileClass::GenericFile);
    }
}
