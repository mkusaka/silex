Name: silex
Version: %{silex_version}
Release: 1
Summary: Native desktop launcher
License: MIT
URL: https://github.com/mkusaka/silex

# The input executable is already built and tested. Avoid postprocessing
# that might alter its contents or add files outside the manifest.
%global debug_package %{nil}
%global _build_id_links none
%global __os_install_post %{nil}

%description
Search applications, files and commands from the keyboard.

%install
mkdir -p "%{buildroot}"
cp -a "%{_sourcedir}/usr" "%{buildroot}/"

%files
%attr(0755,root,root) /usr/bin/silex
%attr(0644,root,root) /usr/share/applications/io.github.mkusaka.silex.desktop
%attr(0644,root,root) %license /usr/share/doc/silex/copyright
%attr(0644,root,root) %doc /usr/share/doc/silex/INSTALL.md
%attr(0644,root,root) /usr/share/icons/hicolor/512x512/apps/silex.png
%attr(0644,root,root) /usr/share/icons/hicolor/512x512@2/apps/silex.png
%attr(0644,root,root) /usr/share/icons/hicolor/1024x1024/apps/silex.png
