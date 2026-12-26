use gtk::gio;
use gtk::glib;

use crate::ui::location::{ShowRequest, folders_to_show, items_to_show};

const BUS_NAME: &str = "org.freedesktop.FileManager1";
const OBJECT_PATH: &str = "/org/freedesktop/FileManager1";
const INTERFACE: &str = "org.freedesktop.FileManager1";
const INTROSPECTION: &str = r#"
<node>
  <interface name="org.freedesktop.FileManager1">
    <method name="ShowFolders">
      <arg type="as" name="URIs" direction="in"/>
      <arg type="s" name="StartupId" direction="in"/>
    </method>
    <method name="ShowItems">
      <arg type="as" name="URIs" direction="in"/>
      <arg type="s" name="StartupId" direction="in"/>
    </method>
    <method name="ShowItemProperties">
      <arg type="as" name="URIs" direction="in"/>
      <arg type="s" name="StartupId" direction="in"/>
    </method>
  </interface>
</node>
"#;

#[derive(Debug)]
pub struct Call {
    pub requests: Vec<ShowRequest>,
    pub startup_id: String,
}

pub fn parse_call(method: &str, parameters: &glib::Variant) -> Option<Call> {
    let (references, startup_id) = parameters.get::<(Vec<String>, String)>()?;
    let requests = match method {
        "ShowFolders" => folders_to_show(&references)
            .into_iter()
            .map(|folder| ShowRequest {
                folder,
                items: Vec::new(),
            })
            .collect(),
        "ShowItems" | "ShowItemProperties" => items_to_show(&references),
        _ => return None,
    };
    Some(Call {
        requests,
        startup_id,
    })
}

pub fn export(
    connection: &gio::DBusConnection,
    show: impl Fn(Call) + 'static,
) -> Result<(), glib::Error> {
    let interface = gio::DBusNodeInfo::for_xml(INTROSPECTION)?
        .lookup_interface(INTERFACE)
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "missing interface"))?;
    connection
        .register_object(OBJECT_PATH, &interface)
        .method_call(move |_, _, _, _, method, parameters, invocation| {
            match parse_call(method, &parameters) {
                Some(call) => {
                    show(call);
                    invocation.return_value(None);
                }
                None => invocation.return_error(gio::DBusError::InvalidArgs, "Invalid arguments"),
            }
        })
        .build()?;
    gio::bus_own_name_on_connection(
        connection,
        BUS_NAME,
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        |_, _| {},
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::gio::prelude::*;

    fn parameters(references: &[&str], startup_id: &str) -> glib::Variant {
        let references: Vec<String> = references.iter().map(|text| text.to_string()).collect();
        (references, startup_id.to_string()).to_variant()
    }

    #[test]
    fn show_folders_opens_each_folder_without_selection() {
        let call = parse_call(
            "ShowFolders",
            &parameters(&["file:///home/u/Music", "file:///tmp"], "token"),
        )
        .unwrap();
        assert_eq!(call.startup_id, "token");
        assert_eq!(call.requests.len(), 2);
        assert_eq!(call.requests[0].folder.uri(), "file:///home/u/Music");
        assert!(call.requests.iter().all(|request| request.items.is_empty()));
    }

    #[test]
    fn show_items_opens_the_parent_and_selects_the_item() {
        let call = parse_call(
            "ShowItems",
            &parameters(&["file:///home/u/Downloads/report%201.pdf"], ""),
        )
        .unwrap();
        assert_eq!(call.requests.len(), 1);
        assert_eq!(call.requests[0].folder.uri(), "file:///home/u/Downloads");
        assert_eq!(call.requests[0].items, ["report 1.pdf"]);
    }

    #[test]
    fn show_item_properties_falls_back_to_showing_the_item() {
        let call = parse_call(
            "ShowItemProperties",
            &parameters(&["file:///etc/hosts"], ""),
        )
        .unwrap();
        assert_eq!(call.requests[0].folder.uri(), "file:///etc");
        assert_eq!(call.requests[0].items, ["hosts"]);
    }

    #[test]
    fn unknown_methods_and_wrong_signatures_are_rejected() {
        assert!(parse_call("Delete", &parameters(&["file:///tmp"], "")).is_none());
        assert!(parse_call("ShowItems", &"file:///tmp".to_variant()).is_none());
    }

    #[test]
    fn introspection_declares_all_three_methods() {
        let node = gio::DBusNodeInfo::for_xml(INTROSPECTION).unwrap();
        let interface = node.lookup_interface(INTERFACE).unwrap();
        for method in ["ShowFolders", "ShowItems", "ShowItemProperties"] {
            assert!(interface.lookup_method(method).is_some());
        }
    }
}
