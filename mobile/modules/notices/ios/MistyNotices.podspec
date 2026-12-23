Pod::Spec.new do |s|
  s.name = 'MistyNotices'
  s.version = '0.1.0'
  s.summary = 'Opens what a Misty notification is about, and takes it away once it was read.'
  s.license = 'AGPL-3.0-or-later'
  s.author = 'Misty'
  s.homepage = 'https://github.com/misty-org/misty'
  s.source = { git: '' }
  s.platforms = { ios: '16.4' }
  s.swift_version = '5.9'
  s.static_framework = true
  s.dependency 'ExpoModulesCore'
  s.source_files = '*.swift'
  s.frameworks = 'UserNotifications'
end
