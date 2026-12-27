extends Node
# Spike: a fixed player that draws a neutral scene file. No code is generated per scene.
# args: scene=<json> profile=<name> port=<tcp port> [still=<png>]
const PROFILES := {
	"draft": {"size": Vector2i(640, 360), "scale": 1.0, "msaa": 0, "gi": false, "ssao": false, "ssr": false, "warm": 4},
	"standard": {"size": Vector2i(1280, 720), "scale": 1.0, "msaa": 1, "gi": true, "ssao": true, "ssr": false, "warm": 40},
	"high": {"size": Vector2i(1920, 1080), "scale": 1.0, "msaa": 2, "gi": true, "ssao": true, "ssr": true, "warm": 40},
	"cinematic": {"size": Vector2i(1920, 1080), "scale": 2.0, "msaa": 2, "gi": true, "ssao": true, "ssr": true, "warm": 60},
	"uhd": {"size": Vector2i(3840, 2160), "scale": 1.0, "msaa": 2, "gi": true, "ssao": true, "ssr": true, "warm": 60},
}
var args := {}
var scene: Dictionary
var view: SubViewport
var cam: Camera3D

func v3(a: Array) -> Vector3: return Vector3(a[0], a[1], a[2])
func col(a: Array) -> Color: return Color(a[0], a[1], a[2])

func _ready() -> void:
	for a in OS.get_cmdline_user_args():
		var kv := a.split("=", true, 1)
		args[kv[0]] = kv[1]
	scene = JSON.parse_string(FileAccess.get_file_as_string(args.scene))
	var p: Dictionary = PROFILES[args.profile]
	view = SubViewport.new()
	view.size = p.size
	view.own_world_3d = true
	view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	view.scaling_3d_scale = p.scale
	view.msaa_3d = p.msaa
	add_child(view)
	build(p)
	run(p)

func build(p: Dictionary) -> void:
	var mats := {}
	for k in scene.materials:
		var d: Dictionary = scene.materials[k]
		var m := StandardMaterial3D.new()
		m.albedo_color = col(d.color)
		m.roughness = d.roughness
		if d.get("grain", false):
			var n := FastNoiseLite.new(); n.frequency = 0.012; n.fractal_octaves = 5
			var g := Gradient.new(); g.set_color(0, Color(0.45, 0.42, 0.4)); g.set_color(1, Color(1.25, 1.2, 1.1))
			var im := n.get_seamless_image(1024, 1024)
			im.generate_mipmaps()
			var out := Image.create(1024, 1024, false, Image.FORMAT_RGB8)
			for y in 1024:
				for x in 1024: out.set_pixel(x, y, g.sample(im.get_pixel(x, y).r))
			out.generate_mipmaps()
			m.albedo_texture = ImageTexture.create_from_image(out)
			m.uv1_triplanar = true; m.uv1_scale = Vector3(0.5, 3, 7)
			m.texture_filter = BaseMaterial3D.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS_ANISOTROPIC
		mats[k] = m
	for d in scene.nodes:
		var n: Node3D
		if d.has("asset"):
			var doc := GLTFDocument.new(); var st := GLTFState.new()
			var err := doc.append_from_file(args.scene.get_base_dir().path_join(d.asset), st)
			assert(err == OK)
			n = doc.generate_scene(st)
		else:
			var b := BoxMesh.new(); b.size = v3(d.box); b.material = mats[d.material]
			n = MeshInstance3D.new(); n.mesh = b
		n.position = v3(d.pos)
		view.add_child(n)
	var sun := DirectionalLight3D.new()
	sun.light_color = col(scene.sun.color); sun.light_energy = scene.sun.energy
	sun.light_angular_distance = 0.5; sun.shadow_enabled = true
	sun.directional_shadow_max_distance = 12
	view.add_child(sun)
	sun.look_at_from_position(Vector3.ZERO, v3(scene.sun.dir))
	var e := Environment.new()
	e.background_mode = Environment.BG_COLOR
	e.background_color = col(scene.sky.color); e.background_energy_multiplier = scene.sky.energy
	e.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	e.ambient_light_color = col(scene.sky.color); e.ambient_light_energy = 0.05 if p.gi else 0.6
	e.tonemap_mode = Environment.TONE_MAPPER_AGX
	e.sdfgi_enabled = p.gi; e.sdfgi_use_occlusion = true; e.sdfgi_min_cell_size = 0.05; e.sdfgi_bounce_feedback = 0.6; e.sdfgi_energy = 1.4
	e.ssao_enabled = p.ssao; e.ssil_enabled = p.ssao; e.ssr_enabled = p.ssr
	var w := WorldEnvironment.new(); w.environment = e; view.add_child(w)
	cam = Camera3D.new(); cam.fov = scene.camera.fov; cam.near = 0.01; cam.far = 60
	view.add_child(cam); cam.make_current()

func pose(t: float) -> void:
	var a: Dictionary = scene.camera.keys[0]; var b: Dictionary = scene.camera.keys[1]
	var u := smoothstep(a.t, b.t, t)
	cam.look_at_from_position(v3(a.pos).lerp(v3(b.pos), u), v3(a.look).lerp(v3(b.look), u))

func run(p: Dictionary) -> void:
	pose(0)
	for i in int(p.warm): await RenderingServer.frame_post_draw
	var ready_ms := Time.get_ticks_msec()
	var tcp := StreamPeerTCP.new()
	if args.has("port"):
		tcp.connect_to_host("127.0.0.1", int(args.port))
		while tcp.get_status() == StreamPeerTCP.STATUS_CONNECTING: tcp.poll(); OS.delay_msec(1)
		if tcp.get_status() != StreamPeerTCP.STATUS_CONNECTED: print("ERR no encoder"); get_tree().quit(2); return
	var frames := int(scene.duration * scene.fps)
	var read := 0; var send := 0; var img: Image
	for f in frames:
		pose(f / float(scene.fps))
		await RenderingServer.frame_post_draw
		var t0 := Time.get_ticks_usec()
		img = view.get_texture().get_image()
		if img == null or img.is_empty(): print("ERR empty image"); get_tree().quit(3); return
		if img.get_format() != Image.FORMAT_RGBA8: img.convert(Image.FORMAT_RGBA8)
		var t1 := Time.get_ticks_usec()
		if args.has("port") and tcp.put_data(img.get_data()) != OK: print("ERR encoder gone"); get_tree().quit(4); return
		read += t1 - t0; send += Time.get_ticks_usec() - t1
	var total := Time.get_ticks_msec() - ready_ms
	var t2 := Time.get_ticks_usec()
	if args.has("still"): img.save_png(args.still)
	print("RESULT profile=%s size=%s gpu=%s startup_ms=%d frames=%d total_ms=%d ms_per_frame=%.1f readback_ms=%.1f send_ms=%.1f png_ms=%.0f vram_mb=%.0f" % [args.profile, p.size, RenderingServer.get_video_adapter_name(), ready_ms, frames, total, total / float(frames), read / 1000.0 / frames, send / 1000.0 / frames, (Time.get_ticks_usec() - t2) / 1000.0, Performance.get_monitor(Performance.RENDER_VIDEO_MEM_USED) / 1048576.0])
	tcp.disconnect_from_host()
	get_tree().quit()
