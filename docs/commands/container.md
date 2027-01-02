---
command: container
group: administration
summary: Start, stop, run and remove containers, volumes and images of Docker or Podman, and give removed ones back.
since: 0.1.16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/container.md -->
<!-- Responsibility:   Documents container. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# container

## Synopsis

```text
container action: <enum(start|stop|run|remove|volume_remove|image_remove|restore)> [name: value]...
```

## Description

`container` drives Docker or Podman without a shell: `runtime: auto` takes Docker when it is installed, otherwise Podman. `start` and `stop` change the state of a container, `run` creates and starts one from an image (`options` go before the image and `command` after it, one argument each), and `remove`, `volume_remove` and `image_remove` remove a container, a volume or an image. A removal that the container is running for needs `force: true`.

A removal keeps a copy in `container-undo/<id>` of the state directory, readable by the account only, before it removes anything. For a container it is the `inspect` of the container, which `restore` turns back into the options of `create`, and a private image made by `commit` that holds its writable layer. For a volume it is a tar archive of the content with owners and modes; when the account cannot read the directory of the volume, as with Docker without root, the runtime gives the archive through a container that is created and never started, for an image the output of `save` with its tags. `undo` runs `restore` of the copy, which recreates the object and starts a container that was running; it refuses when an object of that name exists again. `redo` removes it again with a new copy. `undo` of `start` is `stop` and the other way, and `undo` of `run` removes the container.

What a copy cannot give back is named before the call runs, in the preview, and recorded as irreversible. For a container these are devices, limits, ulimits, sysctls, healthchecks, links, security options and several networks; for a volume a driver other than `local`, a content above `container.volume_copy_max` (1 GiB) and a content that the account cannot read when it is above `container.volume_stream_max` (256 MiB) or the runtime holds no image (try `privilege: elevated`); for an image a size above `container.image_copy_max` (2 GiB); and for all of them the case that the engine has no state directory. The removal still runs, because it was asked for. A restored container is a new one: its processes, memory and open connections are not given back, and it starts from the private image that holds the writable layer.

The `inspect` of a container may hold passwords in its environment. It stays in the state directory with mode 0600 and is never shown, logged or returned.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `action` | `enum(start\|stop\|run\|remove\|volume_remove\|image_remove\|restore)` | required | Change to make: start or stop a container, run a new one from an image, remove a container, a volume or an image, or restore what such a removal kept. |
| `name` | `text` | none | Name of the container, the volume or the image to change; for run the name of the new container. Not used by restore. |
| `runtime` | `enum(auto\|docker\|podman)` | `auto` | Program that runs the containers; auto takes docker when it is installed, otherwise podman. |
| `image` | `text` | none | Image of the container to run. |
| `options` | `list<text>` | none | Options of the run, before the image, such as ["--publish", "8080:80"]; each element is one argument and no shell reads them. They are part of the program text, so pass no password here. |
| `command` | `list<text>` | none | Command and arguments of the container to run, after the image. |
| `force` | `bool` | `false` | With remove: stop a running container first, and give it back running. |
| `id` | `text` | none | Identifier of the copy to restore, as it appears in the state of the entry (copy=<id>). |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `system_program` |
| Reversibility conditions | start and stop are undone by the opposite action and run by removing the container. A removal keeps a copy in the state directory before it removes anything: the configuration and the writable layer of a container, the content of a volume, the saved image with its tags; undo recreates the object from the copy, and refuses when an object of that name exists again. What no copy gives back is named in the preview and recorded as irreversible before the call runs: devices, limits, healthchecks and several networks of a container, a volume of a driver other than local or one that neither the account nor the runtime can copy, an image above 2 GiB, and a run without a state directory. A restored container is a new one: processes, memory and connections are not given back, and it starts from a private image that holds the writable layer. The configuration of a container may hold passwords in its environment: it stays in the state directory with mode 0600 and is never shown or logged. |
| External use | `system_program`: `docker`, `podman`; The container runtime is the program that changes the containers, volumes and images. |

## Examples

Run a container from an image and publish a port.

```nurt example
container action: run name: "web" image: "docker.io/library/nginx" options: ["--publish", "8080:80"]
```

Stop the container; `undo` starts it again.

```nurt example
container action: stop name: "web" runtime: podman
```

Remove the container with its writable layer kept; `undo` recreates it.

```nurt example
container action: remove name: "web" force: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_EXTERNAL_MISSING` | Neither Docker nor Podman is installed. | Install a runtime. |
| `E_NOT_FOUND` | There is no such container to start or stop, or no copy to restore. | Check the name with `docker ps -a`. |
| `E_IN_USE` | The container is running and `force` is not set. | Stop it first or pass `force: true`. |
| `E_EXISTS` | A container of that name exists. | Choose another name. |
| `E_LOG_CONFLICT` | A restore finds an object of the same name. | Remove or rename it, then restore. |
| `E_EXTERNAL_FAILED` | The runtime refused the call; the first part of its message is shown. | Read the message. |

## Related

`start`, `stop` and `restart` handle services of the system, `undo` and `redo` reverse a change.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
