# Costruisce in Blender il modello descritto in «blender.json», un pezzo dopo l'altro. Il file cresce
# mentre il modello viene ancora scritto: qui si rilegge finché non dice «chiuso».
# Lo lancia Ultron dalla console Python di Blender. Il codice è sempre questo: dal modello
# linguistico arrivano solo forme, numeri, colori e nomi, già controllati da mano.rs.
import json
import math
import os
import time

import bmesh
import bpy
from mathutils import Euler, Matrix, Vector

CARTELLA = globals().get("DOVE") or os.path.dirname(os.path.abspath(__file__))
OROLOGIO = globals().get("OROLOGIO") or time.monotonic
RACCOLTA = "Ultron"
MARCHIO = "ultron"  # su ogni pezzo nostro, con il suo nome
OGNI = 0.17     # secondi fra un pezzo e il successivo
CRESCE = 0.45   # quanto ci mette un pezzo a crescere
GIRO = math.radians(34)
GIRA_PER = 7.0  # secondi in cui la vista gira attorno
ABBANDONO = 25  # senza pezzi nuovi per tanto tempo si chiude con quello che c'è
MARGINE = 0.82   # quanta parte della vista riempie la costruzione


def scrivi(esito):
    provvisorio = os.path.join(CARTELLA, "blender-esito.tmp")
    with open(provvisorio, "w", encoding="utf-8") as f:
        json.dump(esito, f)
    for prova in range(50):
        try:
            os.replace(provvisorio, os.path.join(CARTELLA, "blender-esito.json"))
            return
        except PermissionError:
            # Windows non cambia un file mentre qualcuno lo legge.
            if prova == 49:
                raise
            time.sleep(0.01)


def mesh_di(forma, nome, lati):
    """La forma larga quanto deve, con il centro nell'origine."""
    bm = bmesh.new()
    if forma == "box":
        bmesh.ops.create_cube(bm, size=1.0)
    elif forma == "sphere":
        bmesh.ops.create_uvsphere(bm, u_segments=40, v_segments=20, radius=0.5)
    elif forma == "cylinder":
        bmesh.ops.create_cone(bm, cap_ends=True, segments=48, radius1=0.5, radius2=0.5, depth=1.0)
    elif forma == "cone":
        bmesh.ops.create_cone(bm, cap_ends=True, segments=48, radius1=0.5, radius2=0.0, depth=1.0)
    elif forma == "pyramid":
        # Quattro lati allineati agli assi: il cerchio passa per gli angoli del quadrato.
        bmesh.ops.create_cone(bm, cap_ends=True, segments=4, radius1=math.sqrt(0.5), radius2=0.0, depth=1.0)
        bmesh.ops.rotate(bm, verts=bm.verts, cent=(0, 0, 0), matrix=Matrix.Rotation(math.radians(45), 3, "Z"))
    elif forma == "roof":
        # Due falde con il colmo da davanti a dietro: di fronte si vede il triangolo.
        a, b, c = [bm.verts.new((x, -0.5, z)) for x, z in ((-0.5, -0.5), (0.5, -0.5), (0.0, 0.5))]
        d, e, f = [bm.verts.new((x, 0.5, z)) for x, z in ((-0.5, -0.5), (0.5, -0.5), (0.0, 0.5))]
        for faccia in ((a, b, c), (e, d, f), (b, e, f, c), (d, a, c, f), (d, e, b, a)):
            bm.faces.new(faccia)
    else:
        raise ValueError(forma)
    bmesh.ops.scale(bm, verts=bm.verts, vec=lati)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(nome)
    bm.to_mesh(mesh)
    bm.free()
    if forma in ("sphere", "cylinder", "cone"):
        mesh.polygons.foreach_set("use_smooth", [True] * len(mesh.polygons))
        mesh.set_sharp_from_angle(angle=math.radians(35))
    return mesh


def lineare(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def materiale(colore):
    nome = "Ultron " + colore
    mat = bpy.data.materials.get(nome) or bpy.data.materials.new(nome)
    rgba = [lineare(int(colore[i:i + 2], 16) / 255) for i in (1, 3, 5)] + [1.0]
    mat.diffuse_color = rgba
    mat.roughness = 0.75
    if mat.node_tree is None:
        mat.use_nodes = True
    for nodo in mat.node_tree.nodes:
        if nodo.type == "BSDF_PRINCIPLED":
            nodo.inputs["Base Color"].default_value = rgba
            nodo.inputs["Roughness"].default_value = 0.75
    return mat


def nostro(o):
    """Un pezzo fatto qui. Una copia si porta dietro il marchio ma cambia nome: quella è dell'utente.
    Se il pezzo con quel nome non c'è più, è lui che è stato rinominato."""
    marchio = o.get(MARCHIO)
    return marchio is not None and (marchio == o.name or marchio not in bpy.data.objects)


def scena_intatta():
    """La scena con cui Blender si apre: il cubo di sempre, mai toccato."""
    altri = [o for o in bpy.context.scene.objects if o.type not in ("CAMERA", "LIGHT")]
    if len(altri) != 1:
        return None
    cubo = altri[0]
    if cubo.name != "Cube" or cubo.type != "MESH" or cubo.matrix_world != Matrix.Identity(4):
        return None
    mesh = cubo.data
    forma = (len(mesh.vertices), len(mesh.edges), len(mesh.polygons)) == (8, 12, 6) and all(abs(abs(c) - 1) < 1e-5 for v in mesh.vertices for c in v.co)
    aggiunte = (cubo.modifiers or cubo.constraints or cubo.vertex_groups or cubo.particle_systems or cubo.animation_data or cubo.parent
                or mesh.shape_keys or mesh.animation_data or mesh.color_attributes or list(cubo.keys()) or mesh.users != 1
                or cubo.rigid_body or cubo.hide_render or tuple(cubo.color) != (1, 1, 1, 1) or len(mesh.uv_layers) != 1
                or any(e.use_seam or e.use_edge_sharp for e in mesh.edges) or any(c.name != "Collection" for c in cubo.users_collection))
    # Una luce agganciata, un vincolo che lo segue: qualcun altro ha bisogno di quel cubo.
    legati = [u for u in bpy.data.user_map(subset=[cubo])[cubo] if not isinstance(u, (bpy.types.Collection, bpy.types.Scene))]
    return cubo if forma and not aggiunte and not legati and grigio(mesh.materials) else None


def grigio(materiali):
    """Nessun materiale, o quello con cui nasce il cubo."""
    if len(materiali) > 1 or any(m is None or m.name != "Material" or m.animation_data or tuple(round(c, 2) for c in m.diffuse_color) != (0.8, 0.8, 0.8, 1.0) for m in materiali):
        return False
    for m in materiali:
        nodi = m.node_tree.nodes if m.node_tree else []
        if len(nodi) not in (0, 2) or (m.node_tree and m.node_tree.animation_data):
            return False
        for n in nodi:
            if n.type == "BSDF_PRINCIPLED" and (tuple(round(c, 2) for c in n.inputs["Base Color"].default_value) != (0.8, 0.8, 0.8, 1.0)
                                                or n.inputs["Metallic"].default_value != 0 or round(n.inputs["Roughness"].default_value, 2) != 0.5):
                return False
    return True


def ingombro(oggetti):
    punti = [o.matrix_world @ Vector(a) for o in oggetti for a in o.bound_box]
    if not punti:
        return None
    return Vector(map(min, zip(*punti))), Vector(map(max, zip(*punti)))


def fuori(t):
    """Arriva in fretta e si posa, con un filo di slancio."""
    t = min(max(t, 0.0), 1.0)
    return 1 + 2.2 * (t - 1) ** 3 + 1.2 * (t - 1) ** 2


def morbido(t):
    t = min(max(t, 0.0), 1.0)
    return t * t * (3 - 2 * t)


def leggi():
    with open(os.path.join(CARTELLA, "blender.json"), encoding="utf-8") as f:
        return json.load(f)


def strato_di(raccolta):
    return bpy.context.view_layer.layer_collection.children.get(raccolta.name)


def agli_altri(raccolta):
    """Quello che l'utente ha messo nella nostra raccolta esce e resta in vista."""
    fuori_di_qui = bpy.context.scene.collection.objects
    for o in [o for o in raccolta.objects if not nostro(o)]:
        if o.name not in fuori_di_qui:
            fuori_di_qui.link(o)
        raccolta.objects.unlink(o)


class Cantiere:
    def __init__(self, gettone, finestra, area):
        self.gettone, self.finestra, self.area = gettone, finestra, area
        self.pezzi = []    # nome, terra, altezza, quando nasce
        self.presi = 0     # quanti pezzi del file sono già in scena
        self.angoli = []
        self.viste = []
        self.davanti = []  # il modello a cui si aggiunge, se in scena non c'è più
        self.via = None    # la raccolta del modello di prima, messa da parte
        self.nomi = []     # come si chiamavano i suoi pezzi
        self.bordo = None  # da dove comincia il posto libero accanto a quello che c'era
        self.raccolta = self.come = None
        self.aperto = self.chiuso = self.intero = self.detto = False
        self.letto = self.nuovo = self.inizio = self.prima = OROLOGIO()

    def apri(self, dati):
        """Prepara la scena. Gira dal timer e non dalla console: così un annulla riporta tutto a prima."""
        self.aperto, self.come = True, dati["come"]
        scena = bpy.context.scene
        attivo = bpy.context.view_layer.objects.active
        if attivo and attivo.mode != "OBJECT":
            bpy.ops.object.mode_set(mode="OBJECT")
        raccolta = bpy.data.collections.get(RACCOLTA)
        gia = [o for o in raccolta.objects if nostro(o)] if raccolta else []
        if self.come == "again" and not gia:
            self.come = "new"
        if self.come == "add" and gia:
            self.origine = Vector(raccolta.get("origine", (0, 0, 0)))
            self.angoli = [o.matrix_world @ Vector(a) for o in gia for a in o.bound_box]
        else:
            if self.come == "add":
                self.davanti = dati["prima"]
            stesso_posto = Vector(raccolta.get("origine", (0, 0, 0))) if self.come == "again" and gia else None
            if raccolta:
                self.metti_via(raccolta)
            self.origine = stesso_posto or self.posto(self.davanti + dati["pezzi"])
            raccolta = bpy.data.collections.new(RACCOLTA)
        if raccolta.name not in scena.collection.children:
            scena.collection.children.link(raccolta)
        raccolta["origine"], raccolta["gettone"] = list(self.origine), self.gettone
        self.raccolta = raccolta.name
        # Il cubo appena tolto resta fra i selezionati finché la scena non si aggiorna.
        bpy.context.view_layer.update()
        for o in list(bpy.context.view_layer.objects.selected):
            o.select_set(False)
        self.accendi_la_vista()
        self.prendi(dati)

    def metti_via(self, raccolta):
        """Il modello di prima resta nella scena con l'occhio chiuso: due insieme si coprono, e i ritocchi
        fatti a mano non vanno persi."""
        agli_altri(raccolta)
        for o in raccolta.objects:
            nome = o.name
            o.name = nome + " prima"
            self.nomi.append((o.name, nome))
        raccolta.name = RACCOLTA + " prima"
        self.via = raccolta.name
        raccolta.hide_render = True
        if strato_di(raccolta):
            strato_di(raccolta).hide_viewport = True
        bpy.context.view_layer.update()

    def torna_indietro(self):
        """Una modifica rimasta a metà: via i pezzi nuovi, e il modello di prima si rivede com'era."""
        raccolta = bpy.data.collections.get(self.raccolta or "")
        if raccolta and raccolta.get("gettone") == self.gettone:
            for o in [bpy.data.objects.get(n) for n, *_ in self.pezzi]:
                if o and nostro(o):
                    bpy.data.objects.remove(o)
            agli_altri(raccolta)
            bpy.data.collections.remove(raccolta)
        vecchia = bpy.data.collections.get(self.via or "")
        if vecchia:
            for ora, nome in self.nomi:
                if ora in bpy.data.objects:
                    bpy.data.objects[ora].name = nome
            vecchia.name = RACCOLTA
            vecchia.hide_render = False
            if strato_di(vecchia):
                strato_di(vecchia).hide_viewport = False
        self.pezzi, self.viste = [], []

    def posto(self, pezzi):
        """Una scena appena aperta perde il cubo di sempre. In una scena vera ci si mette accanto."""
        cubo = scena_intatta()
        if cubo:
            bpy.data.objects.remove(cubo)
        gia = ingombro([o for o in bpy.context.scene.objects if o.type in ("MESH", "CURVE", "SURFACE", "META", "FONT") and o.visible_get()])
        if not gia:
            return Vector((0, 0, 0))
        largo = max(p["dove"][0] + p["lati"][0] / 2 for p in pezzi) - self.sinistra(pezzi)
        self.bordo = gia[1].x + max(1.0, largo * 0.15)
        return Vector((self.bordo - self.sinistra(pezzi), 0, 0))

    def sinistra(self, pezzi):
        return min(p["dove"][0] - p["lati"][0] / 2 for p in pezzi)

    def fai_posto(self, pezzi):
        """Un pezzo arrivato dopo può essere più largo dei primi: tutto il modello si scosta di lato."""
        if self.bordo is None or not pezzi:
            return
        passo = Vector((self.bordo - self.sinistra(pezzi) - self.origine.x, 0, 0))
        if passo.x <= 1e-6:
            return
        self.origine += passo
        bpy.data.collections[self.raccolta]["origine"] = list(self.origine)
        for nome, *_ in self.pezzi:
            if nome in bpy.data.objects:
                bpy.data.objects[nome].location += passo
        self.angoli = [a + passo for a in self.angoli]

    def prendi(self, dati):
        """Mette in scena i pezzi arrivati dall'ultima lettura, ancora invisibili."""
        ora = OROLOGIO()
        tutti = self.davanti + dati["pezzi"]
        raccolta = bpy.data.collections[self.raccolta]
        self.fai_posto(tutti)
        for p in tutti[self.presi:]:
            mesh = mesh_di(p["forma"], p["nome"], p["lati"])
            mesh.materials.append(materiale(p["colore"]))
            o = bpy.data.objects.new(p["nome"], mesh)
            base = self.origine + Vector(p["dove"])
            o.rotation_euler = Euler([math.radians(g) for g in p["gira"]])
            o.location = base + Vector((0, 0, p["lati"][2] / 2))
            o[MARCHIO] = o.name
            raccolta.objects.link(o)
            gira = o.rotation_euler.to_matrix()
            self.angoli += [o.location + gira @ Vector(a) for a in o.bound_box]
            nasce = max(ora, self.pezzi[-1][3] + OGNI) if self.pezzi else ora
            # Un pezzo dritto cresce da terra, uno inclinato dal suo centro.
            self.pezzi.append((o.name, base.z if not any(p["gira"]) else None, p["lati"][2], nasce))
            self.nuovo = ora
        self.presi = len(tutti)
        self.chiuso, self.intero = self.chiuso or dati["chiuso"], dati["intero"]
        self.posa(ora)

    def posa(self, ora):
        for nome, terra, alto, nasce in self.pezzi:
            o = bpy.data.objects.get(nome)
            if o is None or (nasce + CRESCE + 0.2 < ora and o.scale.x == 1):
                continue
            q = max(fuori((ora - nasce) / CRESCE), 0.0)
            o.hide_viewport = q <= 0.0
            q = max(q, 0.001)
            o.scale = (q, q, q)
            if terra is not None:
                o.location.z = terra + alto / 2 * q

    def pronto(self, ora):
        return self.chiuso and (not self.pezzi or ora >= self.pezzi[-1][3] + CRESCE)

    def vista(self, ora, largo, alto):
        """Centro, distanza e direzione da cui si guarda: gira piano mentre la costruzione cresce.
        «largo» e «alto» sono quanto campo si apre per ogni metro di distanza, dal centro al bordo."""
        gira = GIRO + math.radians(46) * (1 - morbido((ora - self.inizio) / GIRA_PER))
        rotazione = Euler((math.radians(72), 0, gira)).to_quaternion()
        centro = sum(self.angoli, Vector()) / len(self.angoli)
        distanza = 1.0
        # Due passate: la prima misura, la seconda ricentra quello che la prospettiva sposta.
        for _ in range(2):
            visti = [rotazione.inverted() @ (a - centro) for a in self.angoli]
            distanza = max(max(v.z + abs(v.x) / largo, v.z + abs(v.y) / alto) for v in visti)
            xs = [v.x / (distanza - v.z) for v in visti]
            ys = [v.y / (distanza - v.z) for v in visti]
            centro = centro + rotazione @ Vector(((min(xs) + max(xs)) / 2 * distanza, (min(ys) + max(ys)) / 2 * distanza, 0))
        return centro, distanza / MARGINE, rotazione

    def accendi_la_vista(self):
        """Una vista sola, quella che l'utente ha davanti. Le altre restano come le ha messe lui."""
        aree = [a for a in self.finestra.screen.areas if a.type == "VIEW_3D"]
        if self.area in aree:
            area = self.area
        elif aree:
            area = max(aree, key=lambda a: a.width * a.height)
        elif self.area:
            area = self.area
            area.type = "VIEW_3D"
        else:
            return
        spazio = area.spaces.active
        solo_nostra = all(o.type in ("CAMERA", "LIGHT") or MARCHIO in o for o in bpy.context.scene.objects)
        if spazio.shading.type == "WIREFRAME":
            spazio.shading.type = "SOLID"
        if spazio.shading.type == "SOLID":
            spazio.shading.color_type = "MATERIAL"
        if solo_nostra:
            colori(spazio.shading)
            # Le icone della telecamera e della luce finirebbero davanti al modello.
            spazio.overlay.show_extras = False
            spazio.overlay.show_cursor = False
        if spazio.region_3d:
            spazio.region_3d.view_perspective = "PERSP"
            self.viste.append({"area": area, "spazio": spazio, "messa": None})

    def guarda(self, ora):
        if not self.angoli:
            return
        # Quanto ci si avvicina alla posizione giusta a ogni fotogramma: un pezzo nuovo non fa saltare la vista.
        verso = 1 - math.exp(-(ora - self.prima) / 0.22)
        for v in self.viste:
            area, spazio = v["area"], v["spazio"]
            r3d = spazio.region_3d
            regione = next((r for r in area.regions if r.type == "WINDOW"), None)
            if r3d is None or regione is None or not regione.width or not regione.height:
                continue
            if v["messa"] and r3d.view_rotation.rotation_difference(v["messa"]).angle > 0.02:
                # L'utente ha girato la vista: da qui in poi la tiene lui.
                v["spazio"] = None
                continue
            campo = r3d.window_matrix
            if r3d.is_perspective and campo[3][3] == 0 and campo[0][0] > 0:
                largo, alto = 1 / campo[0][0], 1 / campo[1][1]
            else:
                # Al primo giro la vista non si è ancora disegnata: il lato lungo vale 36 mm.
                lungo = max(regione.width, regione.height)
                largo, alto = (36 / spazio.lens * lato / lungo for lato in (regione.width, regione.height))
            centro, distanza, rotazione = self.vista(ora, largo, alto)
            if v["messa"]:
                centro = r3d.view_location.lerp(centro, verso)
                distanza = r3d.view_distance + (distanza - r3d.view_distance) * verso
            r3d.view_location, r3d.view_distance, r3d.view_rotation = centro, distanza, rotazione
            v["messa"] = rotazione
            area.tag_redraw()
        self.viste = [v for v in self.viste if v["spazio"]]
        self.prima = ora

    def finito(self):
        for nome, terra, alto, _ in self.pezzi:
            o = bpy.data.objects.get(nome)
            if o:
                o.hide_viewport = False
                o.scale = (1, 1, 1)
                if terra is not None:
                    o.location.z = terra + alto / 2
        self.concludi("finito", len([n for n, *_ in self.pezzi if n in bpy.data.objects]))

    def concludi(self, stato, pezzi):
        try:
            bpy.ops.ed.undo_push(message="Ultron")
        except RuntimeError:
            pass
        self.detto = True
        scrivi({"gettone": self.gettone, "stato": stato, "pezzi": pezzi})

    def passo(self):
        try:
            with bpy.context.temp_override(window=self.finestra):
                return self.avanza(OROLOGIO())
        except Exception as e:
            if not self.detto:
                perche = f"{type(e).__name__}: {e}"
                if self.come == "again":
                    try:
                        self.torna_indietro()
                    except Exception as altro:
                        perche += f", poi {type(altro).__name__}: {altro}"
                scrivi({"gettone": self.gettone, "stato": "errore", "perche": perche})
            return None

    def avanza(self, ora):
        if not self.aperto or not self.chiuso and ora - self.letto >= 0.1:
            self.letto = ora
            dati = leggi()
            if dati["gettone"] != self.gettone or ora - self.nuovo > ABBANDONO:
                self.chiuso = True
            elif self.aperto:
                self.prendi(dati)
            else:
                self.apri(dati)
        if not self.detto:
            if self.chiuso and not self.intero and self.come == "again":
                self.torna_indietro()
                self.concludi("rimesso", 0)
            elif self.chiuso and not self.aperto:
                self.detto = True
            else:
                self.posa(ora)
                if self.pronto(ora):
                    self.finito()
        self.guarda(ora)
        # Finiti i pezzi la vista completa il suo giro.
        return None if self.detto and (not self.viste or ora - self.inizio > GIRA_PER + 1) else 1 / 60


def colori(ombre):
    ombre.light = "STUDIO"
    ombre.color_type = "MATERIAL"
    ombre.show_shadows = True
    ombre.shadow_intensity = 0.35
    ombre.show_cavity = True
    ombre.cavity_type = "BOTH"


def rimetti(area):
    """La console torna a essere quello che era: Blender tiene l'editor di prima fra gli spazi dell'area."""
    if not area or area.type != "CONSOLE":
        return
    prima = next((s for s in list(area.spaces)[1:] if s.type != "CONSOLE"), None)
    # Un editor di nodi, di immagini o di file ha più facce, e cambiando tipo Blender dimentica quale si vedeva.
    volto = None
    if prima and prima.type == "NODE_EDITOR":
        volto = prima.tree_type
    elif prima and prima.type in ("IMAGE_EDITOR", "DOPESHEET_EDITOR"):
        volto = {"UV": "UV", "TIMELINE": "TIMELINE"}.get(prima.mode)
    elif prima and prima.type == "FILE_BROWSER":
        volto = {"ASSETS": "ASSETS"}.get(prima.browse_mode)
    area.type = prima.type if prima else "VIEW_3D"
    if volto:
        try:
            area.ui_type = volto
        except TypeError:
            pass


def comincia():
    finestra = bpy.context.window or bpy.context.window_manager.windows[0]
    rimetti(bpy.context.area)
    dati = leggi()
    atteso = globals().get("GETTONE")
    if atteso and atteso != dati["gettone"]:
        # È la riga di un lavoro lasciato perdere, letta tardi: quello nuovo ha la sua.
        return None
    # Blender era bloccato e la riga è arrivata tardi: nel frattempo Ultron ha lasciato perdere.
    if dati.get("annullato"):
        scrivi({"gettone": dati["gettone"], "stato": "annullato"})
        return None
    cantiere = Cantiere(dati["gettone"], finestra, bpy.context.area)
    scrivi({"gettone": dati["gettone"], "stato": "cominciato"})
    if not bpy.app.background:
        bpy.app.timers.register(cantiere.passo, first_interval=0.02)
    return cantiere


cantiere = comincia()
