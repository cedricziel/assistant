# The order and entitlements `mac sign_and_notarize` signs the app bundle with.
module MacosSigning
  SERVER_BINARY = "Contents/Resources/assistant"
  # Server.entitlements is for that binary only: the sandbox engine cannot run
  # in the hardened runtime without both of its exceptions. The app gets neither.

  # [path, entitlements or nil] pairs: nested code first, the app last.
  def self.plan(app, entitlements_dir)
    server = "#{app}/#{SERVER_BINARY}"
    raise "#{SERVER_BINARY} is not an executable in #{app}" unless File.executable?(server)

    resources = Dir.glob("#{app}/Contents/Resources/**/*").select { |f| File.file?(f) && File.executable?(f) }
    nested = resources +
      Dir.glob("#{app}/Contents/Frameworks/*.{framework,dylib}") +
      Dir.glob("#{app}/Contents/PlugIns/*.appex")
    entitlements = { server => File.join(entitlements_dir, "Server.entitlements") }
    nested.map { |path| [path, entitlements[path]] } +
      [[app, File.join(entitlements_dir, "Release.entitlements")]]
  end
end
