# RPM spec for Molina (Fedora). Build with: packaging/build-rpm.sh
Name:           molina
Version:        0.1.0
Release:        1%{?dist}
Summary:        Study tracker with practice projects and streaks
License:        MIT
URL:            https://github.com/bruno-nix/molina
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  pkgconf-pkg-config
BuildRequires:  gtk4-devel
BuildRequires:  libadwaita-devel
Requires:       gtk4
Requires:       libadwaita
Requires:       git

%description
Molina remembers where you stopped in each book or website, times your study
sessions, keeps your streak, gives you practice projects and reviews them
from GitHub. It exports Excel and PDF reports.

%prep
%autosetup

%build
cargo build --release

%install
install -Dm755 target/release/molina %{buildroot}%{_bindir}/molina
install -Dm644 data/io.github.brunonix.Molina.desktop %{buildroot}%{_datadir}/applications/io.github.brunonix.Molina.desktop
install -Dm644 data/io.github.brunonix.Molina.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/io.github.brunonix.Molina.svg
install -Dm644 data/io.github.brunonix.Molina.metainfo.xml %{buildroot}%{_datadir}/metainfo/io.github.brunonix.Molina.metainfo.xml

%files
%license LICENSE
%doc README.md
%{_bindir}/molina
%{_datadir}/applications/io.github.brunonix.Molina.desktop
%{_datadir}/icons/hicolor/scalable/apps/io.github.brunonix.Molina.svg
%{_datadir}/metainfo/io.github.brunonix.Molina.metainfo.xml

%changelog
* Sat Nov 28 2026 bruno-nix <bruno-nix@users.noreply.github.com> - 0.1.0-1
- First release
