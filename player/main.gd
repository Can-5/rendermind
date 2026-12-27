extends Node
## Draws a compiled scene and sends every image to RenderMind.
## Called as: rm-player -- <job.json>, with RM_PORT and RM_TOKEN in the environment.

const TONE := {
	"linear": Environment.TONE_MAPPER_LINEAR,
	"aces": Environment.TONE_MAPPER_ACES,
	"agx": Environment.TONE_MAPPER_AGX,
}

## Screen-space effects are wrong at the very edge, so a wider image is drawn and this many pixels are cut off each side.
const MARGIN := 8

var job: Dictionary
var view: SubViewport
var nodes := {}


func _ready() -> void:
	var args := OS.get_cmdline_user_args()
	if args.size() != 1:
		return fail("expected one job file")
	var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(args[0]))
	if parsed is not Dictionary:
		return fail("cannot read the job file")
	job = parsed
	RenderingServer.directional_shadow_atlas_set_size(int(job.shadow_size), false)
	view = SubViewport.new()
	view.size = Vector2i(int(job.width) + 2 * MARGIN, int(job.height) + 2 * MARGIN)
	view.own_world_3d = true
	view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	view.scaling_3d_scale = job.supersample
	view.msaa_3d = int(job.msaa) as Viewport.MSAA
	view.use_debanding = true
	view.positional_shadow_atlas_size = int(job.shadow_size)
	add_child(view)
	if not build():
		return
	for id: String in job.still:
		place(nodes[id], job.still[id])
	run()


func fail(text: String) -> void:
	printerr("PLAYER ERROR: ", text)
	get_tree().quit(1)


func color(a: Array) -> Color:
	# Lights and sky take sRGB colours, RMSF holds linear ones.
	return Color(a[0], a[1], a[2]).linear_to_srgb()


func load_glb(file: String) -> Node:
	var state := GLTFState.new()
	var document := GLTFDocument.new()
	if document.append_from_file(file, state) != OK:
		return null
	return document.generate_scene(state)


func build() -> bool:
	var shapes := {}
	var root := load_glb(job.shapes)
	if root:
		for m: Node in root.find_children("*", "MeshInstance3D", true, false):
			shapes[String(m.name)] = m
	for d: Dictionary in job.nodes:
		var n: Node3D
		match d.kind:
			"shape":
				if not shapes.has(d.id):
					fail("shape %s is missing" % d.id)
					return false
				n = shapes[d.id]
				n.owner = null
				n.get_parent().remove_child(n)
			"model":
				n = Node3D.new()
				var model := load_glb(d.file)
				if not model:
					fail("cannot read the model of %s" % d.id)
					return false
				n.add_child(model)
			"sun":
				var sun := DirectionalLight3D.new()
				sun.light_angular_distance = d.angle
				sun.directional_shadow_max_distance = 30.0
				sun.directional_shadow_split_1 = 0.08
				sun.shadow_bias = 0.03
				sun.shadow_normal_bias = 1.0
				n = sun
			"lamp":
				var lamp := OmniLight3D.new()
				lamp.omni_range = d.range
				lamp.omni_attenuation = 2.0
				lamp.light_size = d.radius
				n = lamp
			"camera":
				var camera := Camera3D.new()
				camera.near = 0.02
				camera.far = 2000.0
				n = camera
			_:
				n = Node3D.new()
		if n is Light3D:
			n.light_color = color(d.color)
			n.light_energy = d.energy
			n.shadow_enabled = true
		view.add_child(n)
		nodes[d.id] = n
	var e := Environment.new()
	e.background_mode = Environment.BG_COLOR
	e.background_color = color(job.sky.color)
	e.background_energy_multiplier = job.sky.energy
	e.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	e.ambient_light_color = color(job.sky.color).lerp(Color.WHITE, 0.6)
	# Without bounced light a flat fill has to stand in for it.
	e.ambient_light_energy = 0.0 if job.gi else job.sky.energy * 0.16
	if not job.gi:
		e.reflected_light_source = Environment.REFLECTION_SOURCE_DISABLED
	e.tonemap_mode = TONE[job.tone_curve]
	e.sdfgi_enabled = job.gi
	e.sdfgi_use_occlusion = true
	e.sdfgi_min_cell_size = 0.05
	e.sdfgi_read_sky_light = true
	e.ssao_enabled = job.ao
	e.ssao_radius = 0.35
	e.ssil_enabled = job.ao
	e.ssr_enabled = job.reflections
	e.ssr_max_steps = 128
	var world := WorldEnvironment.new()
	world.environment = e
	view.add_child(world)
	return true


## Ten numbers: position, rotation, scale. Cameras have their field of view as an eleventh.
func place(n: Node3D, p: Array) -> void:
	var basis := Basis(Quaternion(p[3], p[4], p[5], p[6]).normalized()).scaled_local(Vector3(p[7], p[8], p[9]))
	n.transform = Transform3D(basis, Vector3(p[0], p[1], p[2]))
	if n is Camera3D and p.size() > 10:
		n.fov = rad_to_deg(2.0 * atan(tan(deg_to_rad(p[10]) / 2.0) * view.size.y / job.height))


func pose(image: int) -> void:
	for i in job.moving.size():
		place(nodes[job.moving[i]], job.path[image][i])


func run() -> void:
	var link := StreamPeerTCP.new()
	link.connect_to_host("127.0.0.1", int(OS.get_environment("RM_PORT")))
	while link.get_status() == StreamPeerTCP.STATUS_CONNECTING:
		link.poll()
		OS.delay_msec(1)
	if link.get_status() != StreamPeerTCP.STATUS_CONNECTED:
		return fail("cannot reach RenderMind")
	link.put_data(("RM1 %s %d %d\n" % [OS.get_environment("RM_TOKEN"), int(job.width), int(job.height)]).to_ascii_buffer())

	var samples := int(job.samples)
	var camera := ""
	for frame in job.cameras.size():
		pose(frame * samples)
		if job.cameras[frame] != camera:
			camera = job.cameras[frame]
			(nodes[camera] as Camera3D).make_current()
			# Bounced light builds up over several images.
			for i in int(job.warmup):
				await RenderingServer.frame_post_draw
		for s in samples:
			pose(frame * samples + s)
			await RenderingServer.frame_post_draw
			var image := view.get_texture().get_image()
			if image == null or image.is_empty():
				return fail("the graphics driver returned no image")
			image = image.get_region(Rect2i(MARGIN, MARGIN, int(job.width), int(job.height)))
			image.convert(Image.FORMAT_RGBA8)
			if link.put_data(image.get_data()) != OK:
				return fail("RenderMind closed the connection")
	var stats := {"gpu": RenderingServer.get_video_adapter_name(), "video_memory": Performance.get_monitor(Performance.RENDER_VIDEO_MEM_USED)}
	link.put_data((JSON.stringify(stats) + "\n").to_utf8_buffer())
	link.disconnect_from_host()
	get_tree().quit()
