// Makes the app for the Mac out of the program: "LV1 Mon Recall.app", and with --dmg also the image to download.
//
//   node tools/mac-app.ts <program> <folder> [--dmg <file>]
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { parseArgs } from 'node:util'

const NAME = 'LV1 Mon Recall'
const { values: opt, positionals } = parseArgs({ allowPositionals: true, options: { dmg: { type: 'string' } } })
const [program, folder] = positionals
if (!program || !folder) {
	console.error('node tools/mac-app.ts <program> <folder> [--dmg <file>]')
	process.exit(1)
}
const run = (cmd: string, ...args: string[]) => execFileSync(cmd, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] })
const version = run(resolve(program), '--version').trim().split(' ').at(-1)
const app = join(folder, `${NAME}.app`)
const temp = mkdtempSync(join(tmpdir(), 'monrecall-app-'))

try {
	rmSync(app, { recursive: true, force: true })
	mkdirSync(join(app, 'Contents/MacOS'), { recursive: true })
	mkdirSync(join(app, 'Contents/Resources'))
	copyFileSync(program, join(app, 'Contents/MacOS/lv1-mon-recall'))

	// Icons on a Mac have a margin: 824 of 1024 pixels are the picture.
	const icons = join(temp, 'app.iconset')
	mkdirSync(icons)
	const image = join(import.meta.dirname, '../design/icons/png/4-kopfhoerer-default.png')
	const large = join(temp, 'large.png')
	run('sips', '-z', '824', '824', image, '--out', large)
	run('sips', '-p', '1024', '1024', large)
	for (const size of [16, 32, 128, 256, 512]) {
		run('sips', '-z', `${size}`, `${size}`, large, '--out', join(icons, `icon_${size}x${size}.png`))
		run('sips', '-z', `${size * 2}`, `${size * 2}`, large, '--out', join(icons, `icon_${size}x${size}@2x.png`))
	}
	run('iconutil', '-c', 'icns', icons, '-o', join(app, 'Contents/Resources/app.icns'))

	// The languages are those of desktop.html: without them the page would be told that the user speaks English.
	writeFileSync(
		join(app, 'Contents/Info.plist'),
		`<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key><string>${NAME}</string>
	<key>CFBundleDisplayName</key><string>${NAME}</string>
	<key>CFBundleIdentifier</key><string>io.github.willihelm.lv1-mon-recall</string>
	<key>CFBundleExecutable</key><string>lv1-mon-recall</string>
	<key>CFBundleIconFile</key><string>app</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>${version}</string>
	<key>CFBundleVersion</key><string>${version}</string>
	<key>CFBundleDevelopmentRegion</key><string>en</string>
	<key>CFBundleLocalizations</key><array><string>en</string><string>de</string></array>
	<key>LSApplicationCategoryType</key><string>public.app-category.music</string>
	<key>LSMinimumSystemVersion</key><string>13.0</string>
	<key>NSHighResolutionCapable</key><true/>
	<key>NSLocalNetworkUsageDescription</key><string>To find the LV1 desk and to let the phones of the musicians connect.</string>
	<key>NSBonjourServices</key><array><string>_http._tcp</string></array>
	<key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
</dict>
</plist>
`,
	)
	// Only "ad hoc", we have no certificate of Apple. Without it a downloaded app counts as damaged.
	run('codesign', '--force', '--sign', '-', app)
	console.log(`✓ ${app} (${version})`)

	if (opt.dmg) {
		const content = join(temp, 'dmg')
		mkdirSync(content)
		run('ditto', app, join(content, `${NAME}.app`))
		symlinkSync('/Applications', join(content, 'Applications'))
		run('hdiutil', 'create', '-quiet', '-ov', '-format', 'UDZO', '-volname', NAME, '-srcfolder', content, opt.dmg)
		console.log(`✓ ${opt.dmg}`)
	}
} finally {
	rmSync(temp, { recursive: true, force: true })
}
