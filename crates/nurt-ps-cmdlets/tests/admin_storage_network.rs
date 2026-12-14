// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::admin_storage_network
// Responsibility:   Tests of the Storage, NetTCPIP, NetAdapter and DnsClient cmdlets.
// Dependencies:     nurt_ps_cmdlets, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the `Storage`, `NetTCPIP`, `NetAdapter` and `DnsClient` cmdlets.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]
#![allow(
    unused_imports,
    dead_code,
    missing_docs,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

#[path = "admin_harness/mod.rs"]
mod harness;

use harness::{Harness, arr, first_type, prop, unknown_command};
use nurt_ps_runtime::{Platform, Value};
use serde_json::json;

fn disks() -> Harness {
    Harness::new().respond("disks", "disks.json")
}

fn interfaces() -> Harness {
    Harness::new().respond("network.interfaces", "interfaces.json")
}

fn ports() -> Harness {
    Harness::new().respond("ports", "ports.json")
}

fn storage_disks() -> Vec<serde_json::Value> {
    vec![
        json!({"class": "MSFT_Disk", "properties": {"Number": 0, "FriendlyName": "Samsung SSD", "Size": 512110190592u64, "PartitionStyle": 2, "OperationalStatus": "Online", "IsOffline": false}}),
        json!({"class": "MSFT_Disk", "properties": {"Number": 1, "FriendlyName": "USB Disk", "Size": 32212254720u64, "PartitionStyle": 0, "IsOffline": true}}),
    ]
}

#[test]
fn get_disk_on_windows_queries_the_storage_provider() {
    let outcome = Harness::new()
        .respond_with("windows.cim", storage_disks())
        .run("Get-Disk");
    assert_eq!(
        outcome.texts(),
        vec!["windows.cim \"MSFT_Disk\" namespace: \"root/Microsoft/Windows/Storage\""]
    );
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn get_disk_shapes_msft_disk() {
    let outcome = Harness::new()
        .respond_with("windows.cim", storage_disks())
        .run("Get-Disk");
    let disk = &outcome.outputs[0];
    assert_eq!(prop(disk, "Number"), "0");
    assert_eq!(prop(disk, "FriendlyName"), "Samsung SSD");
    assert_eq!(prop(disk, "Size"), "512110190592");
    assert_eq!(prop(disk, "PartitionStyle"), "GPT");
    assert_eq!(prop(&outcome.outputs[1], "PartitionStyle"), "RAW");
    assert_eq!(
        first_type(disk),
        "Microsoft.Management.Infrastructure.CimInstance#root/Microsoft/Windows/Storage/MSFT_Disk"
    );
}

#[test]
fn get_disk_filters_by_number() {
    let outcome = Harness::new()
        .respond_with("windows.cim", storage_disks())
        .text("Number", "1")
        .run("Get-Disk");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "FriendlyName"), "USB Disk");
}

#[test]
fn get_disk_on_linux_describes_the_mounted_volumes() {
    let outcome = disks().platform(Platform::Linux).run("Get-Disk");
    assert_eq!(outcome.texts(), vec!["disks"]);
    assert_eq!(outcome.outputs.len(), 2);
    assert_eq!(prop(&outcome.outputs[1], "Number"), "1");
}

#[test]
fn get_disk_is_absent_on_macos() {
    let outcome = disks().platform(Platform::MacOs).run("Get-Disk");
    assert!(outcome.result.is_err());
}

#[test]
fn get_partition_on_windows_queries_msft_partition() {
    let partitions = vec![
        json!({"properties": {"DiskNumber": 0, "PartitionNumber": 1, "DriveLetter": "C", "Size": 1000, "Type": "Basic"}}),
        json!({"properties": {"DiskNumber": 1, "PartitionNumber": 1, "DriveLetter": "D", "Size": 2000, "Type": "Basic"}}),
    ];
    let outcome = Harness::new()
        .respond_with("windows.cim", partitions)
        .run("Get-Partition");
    assert!(outcome.texts()[0].starts_with("windows.cim \"MSFT_Partition\""));
    assert_eq!(outcome.outputs.len(), 2);
    assert_eq!(prop(&outcome.outputs[0], "DriveLetter"), "C");
}

#[test]
fn get_partition_filters_by_drive_letter() {
    let partitions = vec![
        json!({"properties": {"DiskNumber": 0, "PartitionNumber": 1, "DriveLetter": "C"}}),
        json!({"properties": {"DiskNumber": 1, "PartitionNumber": 1, "DriveLetter": "D"}}),
    ];
    let outcome = Harness::new()
        .respond_with("windows.cim", partitions)
        .text("DriveLetter", "D:")
        .run("Get-Partition");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "DiskNumber"), "1");
}

#[test]
fn get_volume_lists_mounted_volumes() {
    let outcome = disks().run("Get-Volume");
    assert_eq!(outcome.texts(), vec!["disks"]);
    let volume = &outcome.outputs[0];
    assert_eq!(prop(volume, "DriveLetter"), "C");
    assert_eq!(prop(volume, "FileSystemLabel"), "System");
    assert_eq!(prop(volume, "FileSystem"), "ntfs");
    assert_eq!(prop(volume, "DriveType"), "Fixed");
    assert_eq!(prop(volume, "Size"), "107374182400");
    assert_eq!(prop(volume, "SizeRemaining"), "53687091200");
    assert_eq!(prop(volume, "Path"), "C:/");
}

#[test]
fn get_volume_filters_by_drive_letter() {
    let outcome = disks().text("DriveLetter", "D").run("Get-Volume");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "FileSystemLabel"), "Data");
}

#[test]
fn get_volume_filters_by_label() {
    let outcome = disks().text("FileSystemLabel", "Sys*").run("Get-Volume");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_volume_filters_by_path() {
    let outcome = disks().text("Path", "D:/").run("Get-Volume");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "DriveLetter"), "D");
}

#[test]
fn get_volume_without_gateway_names_disks() {
    let outcome = Harness::new().no_gateway().run("Get-Volume");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("'disks'"));
}

#[test]
fn initialize_disk_sets_the_partition_style() {
    let outcome = Harness::new()
        .text("Number", "1")
        .text("PartitionStyle", "GPT")
        .run("Initialize-Disk");
    assert_eq!(outcome.program(), "disks.initialize 1 style: gpt");
}

#[test]
fn initialize_disk_without_the_command_is_not_implemented() {
    let outcome = Harness::new()
        .fail("disks.initialize", unknown_command("disks.initialize"))
        .text("Number", "2")
        .run("Initialize-Disk");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("disks.initialize"));
}

#[test]
fn new_partition_with_a_size() {
    let outcome = Harness::new()
        .arg("DiskNumber", Value::Int32(1))
        .arg("Size", Value::Int64(10_737_418_240))
        .run("New-Partition");
    assert_eq!(
        outcome.program(),
        "disks.partition 1 action: create size: 10gib"
    );
}

#[test]
fn new_partition_with_the_maximum_size() {
    let outcome = Harness::new()
        .arg("DiskNumber", Value::Int32(1))
        .switch("UseMaximumSize")
        .run("New-Partition");
    assert_eq!(outcome.program(), "disks.partition 1 action: create");
}

#[test]
fn remove_partition_deletes_by_number() {
    let outcome = Harness::new()
        .arg("DiskNumber", Value::Int32(1))
        .arg("PartitionNumber", Value::Int32(2))
        .run("Remove-Partition");
    assert_eq!(
        outcome.program(),
        "disks.partition 1 action: delete number: 2"
    );
    assert_eq!(outcome.asked[0].1, "Remove-Partition");
}

#[test]
fn resize_partition_passes_the_size() {
    let outcome = Harness::new()
        .arg("DiskNumber", Value::Int32(0))
        .arg("PartitionNumber", Value::Int32(3))
        .arg("Size", Value::Int64(5_368_709_120))
        .run("Resize-Partition");
    assert_eq!(
        outcome.program(),
        "disks.partition 0 action: resize number: 3 size: 5gib"
    );
}

#[test]
fn resize_partition_uses_megabytes_for_a_small_size() {
    let outcome = Harness::new()
        .arg("DiskNumber", Value::Int32(0))
        .arg("PartitionNumber", Value::Int32(3))
        .arg("Size", Value::Int64(536_870_912))
        .run("Resize-Partition");
    assert!(outcome.program().ends_with("size: 512mib"));
}

#[test]
fn format_volume_by_drive_letter() {
    let outcome = Harness::new()
        .text("DriveLetter", "d")
        .text("FileSystem", "NTFS")
        .text("NewFileSystemLabel", "Data")
        .run("Format-Volume");
    assert_eq!(
        outcome.program(),
        "disks.format \"D:\" fs: ntfs label: \"Data\""
    );
}

#[test]
fn format_volume_maps_fat32_to_vfat() {
    let outcome = Harness::new()
        .text("DriveLetter", "E:")
        .text("FileSystem", "FAT32")
        .run("Format-Volume");
    assert_eq!(outcome.program(), "disks.format \"E:\" fs: vfat");
}

#[test]
fn format_volume_by_path_on_linux() {
    let outcome = Harness::new()
        .platform(Platform::Linux)
        .text("Path", "/dev/sdb1")
        .text("FileSystem", "ext4")
        .run("Format-Volume");
    assert_eq!(outcome.program(), "disks.format \"/dev/sdb1\" fs: ext4");
}

#[test]
fn format_volume_needs_a_target() {
    let outcome = Harness::new()
        .text("FileSystem", "ntfs")
        .run("Format-Volume");
    assert!(outcome.result.is_err());
}

#[test]
fn format_volume_under_what_if_is_a_preview() {
    let outcome = Harness::new()
        .text("DriveLetter", "D")
        .text("FileSystem", "ntfs")
        .what_if()
        .run("Format-Volume");
    assert!(outcome.programs[0].1);
}

#[test]
fn get_net_adapter_lists_interfaces() {
    let outcome = interfaces().run("Get-NetAdapter");
    assert_eq!(outcome.texts(), vec!["network.interfaces"]);
    assert_eq!(outcome.outputs.len(), 2);
    let adapter = &outcome.outputs[0];
    assert_eq!(prop(adapter, "Name"), "Ethernet");
    assert_eq!(prop(adapter, "Status"), "Up");
    assert_eq!(prop(adapter, "InterfaceIndex"), "12");
    assert_eq!(prop(adapter, "MacAddress"), "00-15-5D-01-02-03");
    assert_eq!(prop(adapter, "MtuSize"), "1500");
    assert_eq!(prop(adapter, "MediaType"), "Wired");
}

#[test]
fn get_net_adapter_maps_down_to_disconnected() {
    let outcome = interfaces().run("Get-NetAdapter");
    assert_eq!(prop(&outcome.outputs[1], "Status"), "Disconnected");
}

#[test]
fn get_net_adapter_filters_by_name() {
    let outcome = interfaces().text("Name", "Wi*").run("Get-NetAdapter");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "Name"), "Wi-Fi");
}

#[test]
fn get_net_adapter_names_the_cim_class() {
    let outcome = interfaces().run("Get-NetAdapter");
    assert_eq!(
        first_type(&outcome.outputs[0]),
        "Microsoft.Management.Infrastructure.CimInstance#root/StandardCimv2/MSFT_NetAdapter"
    );
}

#[test]
fn get_net_ip_address_lists_every_address() {
    let outcome = interfaces().run("Get-NetIPAddress");
    assert_eq!(outcome.outputs.len(), 3);
    assert_eq!(prop(&outcome.outputs[0], "IPAddress"), "192.0.2.10");
    assert_eq!(prop(&outcome.outputs[0], "PrefixLength"), "24");
    assert_eq!(prop(&outcome.outputs[0], "AddressFamily"), "IPv4");
    assert_eq!(prop(&outcome.outputs[0], "InterfaceAlias"), "Ethernet");
    assert_eq!(prop(&outcome.outputs[1], "AddressFamily"), "IPv6");
    assert_eq!(prop(&outcome.outputs[1], "PrefixLength"), "64");
}

#[test]
fn get_net_ip_address_filters_by_family() {
    let outcome = interfaces()
        .text("AddressFamily", "IPv4")
        .run("Get-NetIPAddress");
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn get_net_ip_address_filters_by_alias() {
    let outcome = interfaces()
        .text("InterfaceAlias", "Wi-Fi")
        .run("Get-NetIPAddress");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "IPAddress"), "198.51.100.3");
}

#[test]
fn get_net_ip_address_filters_by_address() {
    let outcome = interfaces()
        .text("IPAddress", "198.51.100.3")
        .run("Get-NetIPAddress");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_net_route_reads_the_routing_table() {
    let routes = vec![
        json!({"destination": "default", "gateway": "192.0.2.1", "interface": "Ethernet", "metric": 25}),
    ];
    let outcome = Harness::new()
        .respond_with("network.routes", routes)
        .run("Get-NetRoute");
    assert_eq!(outcome.texts(), vec!["network.routes"]);
    assert_eq!(prop(&outcome.outputs[0], "DestinationPrefix"), "default");
    assert_eq!(prop(&outcome.outputs[0], "NextHop"), "192.0.2.1");
    assert_eq!(prop(&outcome.outputs[0], "RouteMetric"), "25");
}

#[test]
fn get_net_route_without_the_command_is_not_implemented() {
    let outcome = Harness::new()
        .fail("network.routes", unknown_command("network.routes"))
        .run("Get-NetRoute");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("network.routes"));
}

#[test]
fn new_net_route_adds_the_default_route() {
    let outcome = Harness::new()
        .text("DestinationPrefix", "0.0.0.0/0")
        .text("NextHop", "192.0.2.1")
        .text("InterfaceAlias", "Ethernet")
        .arg("RouteMetric", Value::Int32(10))
        .run("New-NetRoute");
    assert_eq!(
        outcome.program(),
        "network.route_add \"default\" gateway: \"192.0.2.1\" interface: \"Ethernet\" metric: 10"
    );
}

#[test]
fn new_net_route_adds_a_network_route() {
    let outcome = Harness::new()
        .text("DestinationPrefix", "198.51.100.128/25")
        .text("NextHop", "198.51.100.1")
        .run("New-NetRoute");
    assert_eq!(
        outcome.program(),
        "network.route_add \"198.51.100.128/25\" gateway: \"198.51.100.1\""
    );
}

#[test]
fn remove_net_route_removes_by_prefix() {
    let outcome = Harness::new()
        .text("DestinationPrefix", "198.51.100.0/24")
        .run("Remove-NetRoute");
    assert_eq!(
        outcome.program(),
        "network.route_remove \"198.51.100.0/24\""
    );
    assert_eq!(outcome.asked[0].1, "Remove-NetRoute");
}

#[test]
fn net_route_needs_a_prefix() {
    let outcome = Harness::new().run("New-NetRoute");
    assert!(outcome.result.is_err());
}

#[test]
fn get_net_tcp_connection_reads_all_tcp_sockets() {
    let outcome = ports().run("Get-NetTCPConnection");
    assert_eq!(outcome.texts(), vec!["ports state: all protocol: tcp"]);
    assert_eq!(outcome.outputs.len(), 2);
    let listener = &outcome.outputs[0];
    assert_eq!(prop(listener, "LocalAddress"), "0.0.0.0");
    assert_eq!(prop(listener, "LocalPort"), "443");
    assert_eq!(prop(listener, "State"), "Listen");
    assert_eq!(prop(listener, "OwningProcess"), "4");
}

#[test]
fn get_net_tcp_connection_listen_asks_for_listeners() {
    let outcome = ports().text("State", "Listen").run("Get-NetTCPConnection");
    assert_eq!(outcome.texts(), vec!["ports state: listen protocol: tcp"]);
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_net_tcp_connection_established_state() {
    let outcome = ports()
        .text("State", "Established")
        .run("Get-NetTCPConnection");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "RemoteAddress"), "93.184.216.34");
    assert_eq!(prop(&outcome.outputs[0], "RemotePort"), "443");
}

#[test]
fn get_net_tcp_connection_filters_by_local_port() {
    let outcome = ports()
        .text("LocalPort", "50321")
        .run("Get-NetTCPConnection");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "OwningProcess"), "1200");
}

#[test]
fn get_net_tcp_connection_filters_by_process() {
    let outcome = ports()
        .text("OwningProcess", "4")
        .run("Get-NetTCPConnection");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_net_tcp_connection_works_on_linux() {
    let outcome = ports()
        .platform(Platform::Linux)
        .run("Get-NetTCPConnection");
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn get_net_udp_endpoint_reads_udp_sockets() {
    let outcome = ports().run("Get-NetUDPEndpoint");
    assert_eq!(outcome.texts(), vec!["ports state: all protocol: udp"]);
}

#[test]
fn get_dns_client_server_address_reads_the_dns_configuration() {
    let outcome = Harness::new()
        .respond_with(
            "network.dns",
            vec![json!({"interface": "Ethernet", "index": 12, "servers": ["1.1.1.1"]})],
        )
        .run("Get-DnsClientServerAddress");
    assert_eq!(outcome.texts(), vec!["network.dns"]);
    assert_eq!(prop(&outcome.outputs[0], "InterfaceAlias"), "Ethernet");
}

#[test]
fn get_dns_client_server_address_without_the_command() {
    let outcome = Harness::new()
        .fail("network.dns", unknown_command("network.dns"))
        .run("Get-DnsClientServerAddress");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
}

#[test]
fn set_dns_client_server_address_sets_servers() {
    let outcome = Harness::new()
        .text("InterfaceAlias", "Ethernet")
        .arg("ServerAddresses", arr(&["1.1.1.1", "8.8.8.8"]))
        .run("Set-DnsClientServerAddress");
    assert_eq!(
        outcome.program(),
        "network.dns_set [\"1.1.1.1\", \"8.8.8.8\"] interface: \"Ethernet\""
    );
}

#[test]
fn set_dns_client_server_address_resets_to_automatic() {
    let outcome = Harness::new()
        .text("InterfaceAlias", "Ethernet")
        .switch("ResetServerAddresses")
        .run("Set-DnsClientServerAddress");
    assert_eq!(
        outcome.program(),
        "network.dns_set [] interface: \"Ethernet\""
    );
}

#[test]
fn set_dns_client_server_address_needs_servers_or_reset() {
    let outcome = Harness::new()
        .text("InterfaceAlias", "Ethernet")
        .run("Set-DnsClientServerAddress");
    assert!(outcome.result.is_err());
}

#[test]
fn set_dns_client_server_address_without_an_interface() {
    let outcome = Harness::new()
        .texts("ServerAddresses", &["9.9.9.9"])
        .run("Set-DnsClientServerAddress");
    assert_eq!(outcome.program(), "network.dns_set [\"9.9.9.9\"]");
}

fn answers() -> Vec<serde_json::Value> {
    vec![json!({"name": "example.org", "type": "a", "ttl": 300, "address": "93.184.216.34"})]
}

#[test]
fn resolve_dns_name_asks_the_resolver() {
    let outcome = Harness::new()
        .respond_with("network.resolve", answers())
        .text("Name", "example.org")
        .run("Resolve-DnsName");
    assert_eq!(outcome.program(), "network.resolve \"example.org\"");
    assert_eq!(prop(&outcome.outputs[0], "Name"), "example.org");
    assert_eq!(prop(&outcome.outputs[0], "Type"), "A");
    assert_eq!(prop(&outcome.outputs[0], "TTL"), "300");
    assert_eq!(prop(&outcome.outputs[0], "IPAddress"), "93.184.216.34");
}

#[test]
fn resolve_dns_name_passes_type_and_server() {
    let outcome = Harness::new()
        .text("Name", "example.org")
        .text("Type", "MX")
        .text("Server", "192.0.2.53")
        .run("Resolve-DnsName");
    assert_eq!(
        outcome.program(),
        "network.resolve \"example.org\" type: mx server: \"192.0.2.53\""
    );
}

#[test]
fn resolve_dns_name_runs_once_per_name() {
    let outcome = Harness::new()
        .arg("Name", arr(&["a.example", "b.example"]))
        .run("Resolve-DnsName");
    assert_eq!(outcome.programs.len(), 2);
}

#[test]
fn test_connection_pings() {
    let outcome = Harness::new()
        .respond_with(
            "network.ping",
            vec![json!({"received": 2, "loss": 0.0, "rtt_avg": 12.5})],
        )
        .text("TargetName", "example.org")
        .arg("Count", Value::Int32(2))
        .run("Test-Connection");
    assert_eq!(outcome.program(), "network.ping \"example.org\" count: 2");
    assert_eq!(prop(&outcome.outputs[0], "Status"), "Success");
    assert_eq!(prop(&outcome.outputs[0], "Destination"), "example.org");
}

#[test]
fn test_connection_quiet_returns_a_boolean() {
    let outcome = Harness::new()
        .respond_with("network.ping", vec![json!({"received": 3})])
        .text("TargetName", "example.org")
        .switch("Quiet")
        .run("Test-Connection");
    assert_eq!(outcome.outputs, vec![Value::Bool(true)]);
}

#[test]
fn test_connection_quiet_false_when_nothing_answers() {
    let outcome = Harness::new()
        .respond_with("network.ping", vec![json!({"received": 0, "loss": 100.0})])
        .text("TargetName", "203.0.113.1")
        .switch("Quiet")
        .run("Test-Connection");
    assert_eq!(outcome.outputs, vec![Value::Bool(false)]);
}

#[test]
fn test_connection_reports_timeouts() {
    let outcome = Harness::new()
        .respond_with("network.ping", vec![json!({"received": 0, "loss": 100.0})])
        .text("TargetName", "203.0.113.1")
        .run("Test-Connection");
    assert_eq!(prop(&outcome.outputs[0], "Status"), "TimedOut");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
