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
  #
  # The check notices a missing entitlement only where macOS enforces the
  # hardened runtime. GitHub's macOS runners, the release's included, have
  # System Integrity Protection disabled and do not; see `control`.
  def self.sign(app, entitlements_dir, identity, check, run)
    timestamp = identity == "-" ? [] : ["--timestamp"]
    plan(app, entitlements_dir).each do |path, entitlements|
      extra = entitlements ? ["--entitlements", entitlements] : []
      run.call("codesign", "--force", "--sign", identity, "--options", "runtime", *timestamp, *extra, path)
    end
    run.call("codesign", "--verify", "--deep", "--strict", app)
    run.call(check, "#{app}/#{SERVER_BINARY}")
  end

  # What a passing check of the signed `server` is worth on this machine. Signs
  # it again without entitlements: a check that then fails shows the hardened
  # runtime is enforced. One that still passes shows nothing either way, as on a
  # machine with System Integrity Protection off. `passes` runs one command and
  # says whether it succeeded.
  def self.control(server, check, run, passes)
    run.call("codesign", "--force", "--sign", "-", "--options", "runtime", server)
    if passes.call(check, server)
      "::warning::This machine does not enforce the hardened runtime: the server also passes " \
        "without its entitlements. This run proves that signing works and the signed server runs. " \
        "The entitlements are NOT proven."
    else
      "This machine enforces the hardened runtime: the check fails without the entitlements " \
        "and passes with them, so the entitlements are proven."
    end
  end
end
