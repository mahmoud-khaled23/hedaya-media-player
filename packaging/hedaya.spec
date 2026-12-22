Name:           hedaya
Version:        1.1.0
Release:        1%{?dist}
Summary:        Lightweight native music player for Fedora Linux

License:        GPL-3.0-or-later
URL:            https://github.com/mahmoud-khaled23/hedaya-media-player
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  rust
BuildRequires:  cargo
BuildRequires:  gcc
BuildRequires:  gtk4-devel
BuildRequires:  libadwaita-devel
BuildRequires:  gstreamer1-devel
BuildRequires:  gstreamer1-plugins-base-devel
BuildRequires:  sqlite-devel
BuildRequires:  pkgconf-pkg-config
BuildRequires:  desktop-file-utils

Requires:       gtk4
Requires:       libadwaita
Requires:       gstreamer1
Requires:       gstreamer1-plugins-base
Requires:       gstreamer1-plugins-good
Requires:       sqlite-libs
Recommends:     gstreamer1-plugins-bad-free
Recommends:     gstreamer1-plugin-libav

%description
Hedaya is a lightweight, offline-first music player for Fedora Linux and GNOME.
It provides local library management, gapless playback, playlists, and MPRIS
integration using GTK4, libadwaita, and GStreamer.

%prep
%autosetup -n %{name}-%{version}

%build
unset CARGO_TARGET_DIR
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export CARGO_NET_OFFLINE=true
cargo build --release --locked --offline

%install
install -Dpm0755 target/release/hedaya %{buildroot}%{_bindir}/hedaya
install -Dpm0644 data/io.github.hedayaplayer.Hedaya.desktop \
  %{buildroot}%{_datadir}/applications/io.github.hedayaplayer.Hedaya.desktop
install -Dpm0644 data/io.github.hedayaplayer.Hedaya.metainfo.xml \
  %{buildroot}%{_metainfodir}/io.github.hedayaplayer.Hedaya.metainfo.xml
install -Dpm0644 data/io.github.hedayaplayer.Hedaya.gschema.xml \
  %{buildroot}%{_datadir}/glib-2.0/schemas/io.github.hedayaplayer.Hedaya.gschema.xml
install -Dpm0644 data/icons/hicolor/scalable/apps/io.github.hedayaplayer.Hedaya.svg \
  %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/io.github.hedayaplayer.Hedaya.svg
install -Dpm0644 data/icons/hicolor/symbolic/apps/io.github.hedayaplayer.Hedaya-symbolic.svg \
  %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/io.github.hedayaplayer.Hedaya-symbolic.svg

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/io.github.hedayaplayer.Hedaya.desktop
appstreamcli validate --no-net %{buildroot}%{_metainfodir}/io.github.hedayaplayer.Hedaya.metainfo.xml

%post
glib-compile-schemas %{_datadir}/glib-2.0/schemas >/dev/null 2>&1 || :
gtk-update-icon-cache -q %{_datadir}/icons/hicolor >/dev/null 2>&1 || :
update-desktop-database -q %{_datadir}/applications >/dev/null 2>&1 || :

%postun
glib-compile-schemas %{_datadir}/glib-2.0/schemas >/dev/null 2>&1 || :
gtk-update-icon-cache -q %{_datadir}/icons/hicolor >/dev/null 2>&1 || :
update-desktop-database -q %{_datadir}/applications >/dev/null 2>&1 || :

%files
%license LICENSE
%doc README.md
%{_bindir}/hedaya
%{_datadir}/applications/io.github.hedayaplayer.Hedaya.desktop
%{_metainfodir}/io.github.hedayaplayer.Hedaya.metainfo.xml
%{_datadir}/glib-2.0/schemas/io.github.hedayaplayer.Hedaya.gschema.xml
%{_datadir}/icons/hicolor/scalable/apps/io.github.hedayaplayer.Hedaya.svg
%{_datadir}/icons/hicolor/symbolic/apps/io.github.hedayaplayer.Hedaya-symbolic.svg

%changelog
* Tue Dec 22 2026 Hedaya Contributors <hedaya@localhost> - 1.1.0-1
- Everyday library improvements: favorites, history, search, and folder management
- Keep restored playback position on the track that owns it

* Mon Dec 21 2026 Hedaya Contributors <hedaya@localhost> - 1.0.0-1
- Initial Fedora package
