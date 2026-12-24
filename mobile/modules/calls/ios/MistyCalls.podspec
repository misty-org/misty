Pod::Spec.new do |s|
  s.name = 'MistyCalls'
  s.version = '0.1.0'
  s.summary = 'Shows a call over other apps and shares the screen in it.'
  s.license = 'AGPL-3.0-or-later'
  s.author = 'Misty'
  s.homepage = 'https://github.com/misty-org/misty'
  s.source = { git: '' }
  s.platforms = { ios: '16.4' }
  s.swift_version = '5.9'
  s.static_framework = true
  s.dependency 'ExpoModulesCore'
  s.source_files = '*.swift'
  s.frameworks = 'AVFoundation', 'ReplayKit', 'UIKit'
end
