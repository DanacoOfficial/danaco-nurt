---
command: network.route_add
group: administration
summary: Add a route to the routing table.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/network.route_add.md -->
<!-- Responsibility:   Documents network.route_add. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# network.route_add

## Synopsis

```text
network.route_add <destination> [name: value]...
```

## Description

`network.route_add` adds a route to the routing table: `RTM_NEWROUTE` of rtnetlink on Linux (`ip route add` when netlink is not available, with the note `native_fallback`), `route add` on macOS and `netsh interface ipv4|ipv6 add route` on Windows. `destination` is a network in CIDR form, a host address or `default`. A route needs a `gateway` or an `interface`. When the table already holds a route with the same destination, next hop, interface and metric, nothing is changed and the report states `unchanged`. `undo` removes the route with `network.route_remove`.

On Windows a route belongs to an interface: without `interface` the command takes the interface whose link contains the gateway, and fails with `E_MISSING_PARAM` when there is none. After the change it reads the table again, and a route that is not there is the error `E_STAGE_FAILED`.

Routes and DNS are read before the change. The report holds the state before and after (`via=<gateway> dev=<interface> metric=<n>` for a route, `servers=<list>;search=<list>` for DNS), and `undo` restores it.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `destination` | `text` | required | Network in CIDR form, a host address or default. |
| `gateway` | `text` | none | Next hop. Required unless interface is given. |
| `interface` | `text` | none | Interface of the route. |
| `metric` | `int` | none | Metric of the route. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | `undo` removes the route; a route that already exists is left alone. |
| External use | `system_program`: `ip`, `route`, `netstat`, `resolvectl`, `networksetup`, `netsh`, `reg`, `ipconfig`; On Linux routes go through rtnetlink and DNS through systemd-resolved on the system bus, with ip and resolvectl as the fallback; elsewhere routes and DNS are read and changed through route, netstat and networksetup, and on Windows through netsh, with the search list of DNS in the registry (reg) and the resolver cache flushed by ipconfig. |

## Examples

Route a network through a gateway.

```nurt example
network.route_add "10.9.0.0/16" gateway: "203.0.113.5" privilege: elevated
```

Route a network over an interface with a metric.

```nurt example
network.route_add "10.20.0.0/16" interface: "eth0" metric: 200 privilege: elevated
```

Set the default route.

```nurt example
network.route_add "default" gateway: "203.0.113.1" privilege: elevated
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_INVALID_VALUE` | A value is not an address, a network or an interface name. | Correct the value. |
| `E_MISSING_PARAM` | Neither `gateway` nor `interface` is given, or no interface of Windows reaches the gateway. | Name the next hop or the interface. |
| `E_PRIVILEGE` | The program of the system refused the change for want of rights. | Repeat the call with `privilege: elevated`. |

## Related

`network.route_remove` removes routes and `network.dns_set` sets name servers.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
