<p align="center">
  <img
src="https://github.com/Karlito05/TelemetryLMU/blob/egui/public/icons/Logo.svg" width="128" alt="Our Logo"/>
</p>

<h1 align="center">Telemetry LMU</h1>

<p align="center">
  <strong>The ultimate telemetry visualization
tool for Le Mans Ultimate.</strong>
</p>

## Demo

https://youtu.be/aW0ga2AiyTQ

<img src="https://github.com/Karlito05/TelemetryLMU/blob/egui/Demo.png" />

## Quick Start

### Windows

1. Navigate to the [Releases](https://github.com/Karlito05/TelemetryLMU/releases).
2. Download and run the latest `.exe` installer.

### Linux

1. **Prerequisite:** Install [SIMple Bridge](https://github.com/Karlito05/SIMple-Bridge)
2. Download the Arch Linux or Debian package from our [Releases](https://github.com/Karlito05/TelemetryLMU/releases).

## Features

### Telemetry Page

- **Customizable Layout**
- **Multiple Graph Types**
- **Customizable Graphs**

### Car Info Page

- **Detailed info**
- **Automatic detection**

### Map Page

- **See where you drove**
- **Detailed delta and inputs**
- **Learn faster**

## Building

### Prerequisites

- Rust **Nightly**
- Docker (Optional - for packaging)

### How to build

1. Clone this repository with `git clone https://github.com/Karlito05/TelemetryLMU.git`
2. Change directory to be in the root of the project with `cd ./TelemetryLMU`
3. Build with `cargo build` or directly run with `cargo run`

4. Optionally you can make packages via running the `package_all.sh` in the root of the project.

## How it works

This app is made fully in rust! On the frontend side of things I am using [egui](https://github.com/emilk/egui) but almost all of the elements seen are custom made via the painter functionality.

On the backend side of things stuff gets more interesting. A thread (separate to the UI) is running a "telemetry provider" manages all of the needed telemetry data. This means that the UI doesn't have to refresh when the app is minimized or when pages that don't need to update constantly (like the map page) are open. The logger is also very light weight on the CPU. It takes up a lot of RAM (around 200Mb) due to the amounts of data it is working with. However doing it this way ensures a smoother experience for the user!

## Credits

- This project relies heavily on the [egui](https://github.com/emilk/egui) library.
- Thanks to [Thrillonek](https://github.com/Thrillonek) for helping with the UI design.
