%global debug_package %{nil}

Name: jubbio
Version: %{jubbio_version}
Release: 1
Summary: Jubbio Desktop App
License: AGPL-3.0
URL: https://jubbio.com

%description
Jubbio desktop client for messaging and voice chat.

%install
mkdir -p "%{buildroot}"
cp -a "%{jubbio_payload}/usr" "%{buildroot}/"

%files
%{_bindir}/Jubbio
%{_datadir}/applications/jubbio.desktop
%{_datadir}/icons/hicolor/256x256/apps/jubbio.png
%doc %{_datadir}/doc/jubbio/
