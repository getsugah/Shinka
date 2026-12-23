Name: shinka
Version: 0.20.0
Release: 1%{?dist}
Summary: Shinka desktop optimizer and local inference client
License: LicenseRef-Proprietary AND MIT
Source0: shinka.tar
ExclusiveArch: x86_64
Requires: shinka-server = %{version}-%{release}, qt6-qtdeclarative, qt6-qtsvg, qt6-qthttpserver >= 6.8, qrencode-libs
%global debug_package %{nil}
%global __provides_exclude_from ^/usr/lib/shinka/.*$
%global __requires_exclude ^lib(ggml|llama|mtmd).*$
%description
Shinka graphical optimizer with Sora UI.

%package engine
Summary: Private llama.cpp b13530 CPU and Vulkan runtime
License: MIT
Requires: libgomp, vulkan-loader
%description engine
Private engine binaries for Shinka.

%package cli
Summary: Shinka command line interface
Requires: shinka-engine = %{version}-%{release}, curl, ca-certificates
%description cli
Local GGUF management, optimization and inference.

%package server
Summary: Shinka user service
Requires: shinka-cli = %{version}-%{release}
%description server
User service and documentation for the inference API.

%install
mkdir -p %{buildroot}
tar -xf %{SOURCE0} -C %{buildroot}

%files
/usr/bin/shinka-ui
/usr/share/shinka
/usr/share/applications/org.sora.Shinka.desktop
/usr/share/icons/hicolor/scalable/apps/org.sora.Shinka.svg
/usr/share/metainfo/org.sora.Shinka.metainfo.xml
%files engine
/usr/lib/shinka
/usr/share/doc/shinka-engine
%files cli
/usr/bin/shinka
/usr/share/doc/shinka-cli
%files server
/usr/lib/systemd/user/shinka.service
/usr/share/doc/shinka-server
