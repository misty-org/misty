Pod::Spec.new do |s|
  s.name = 'MistyFolders'
  s.version = '0.1.0'
  s.summary = "Folders on this phone, for Misty's Files."
  s.license = 'AGPL-3.0-or-later'
  s.author = 'Misty'
  s.homepage = 'https://github.com/misty-org/misty'
  s.source = { git: '' }
  s.platforms = { ios: '16.4' }
  s.swift_version = '5.9'
  s.static_framework = true
  s.dependency 'ExpoModulesCore'
  s.source_files = '*.swift'
  s.frameworks = 'Photos', 'PhotosUI', 'QuickLookThumbnailing', 'UIKit', 'UniformTypeIdentifiers'
end
