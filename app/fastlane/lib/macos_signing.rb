# How `mac sign_and_notarize` signs the app bundle, and checks it before Apple
# sees it.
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

  # Sign the bundle with `identity` ("-" for ad hoc) in the hardened runtime,
  # then run `check` on the signed server binary. `run` executes one command
  # and raises when it fails.
  def self.sign(app, entitlements_dir, identity, check, run)
    timestamp = identity == "-" ? [] : ["--timestamp"]
    plan(app, entitlements_dir).each do |path, entitlements|
      extra = entitlements ? ["--entitlements", entitlements] : []
      run.call("codesign", "--force", "--sign", identity, "--options", "runtime", *timestamp, *extra, path)
    end
    run.call("codesign", "--verify", "--deep", "--strict", app)
    run.call(check, "#{app}/#{SERVER_BINARY}")
  end
end
