<h1 align="center">Drawer Studio</h1>

<p align="center">
  <b>Turn a messy tool drawer into 3D-printed bins and holders that fit it exactly.</b><br>
  Runs on your own PC. No account, no cloud, no CAD skills.
</p>

![A red tool drawer filled with printed holders for wrenches, sockets, bits and screwdrivers, and labelled bins](docs/hero.jpg)

| | |
| --- | --- |
| **Fits your drawer** | Enter its size and draw the layout on a plan |
| **Bins in any shape** | Rounded inside, with dividers and labels |
| **Holders for real tools** | Sockets, wrenches, screwdrivers, pliers, bits, drills and hex keys |
| **Pockets from a photo** | Photograph a tool on a sheet of paper and get an insert cut to its shape |
| **Hidden magnets** | Sealed into the bases, so nothing slides |
| **Fits your printer** | Anything bigger than the bed is split for you |
| **mm or inches** | Type `560 mm`, `3/8 in` or `22 1/16` |

**[Get started](#get-started)** · **[Printing](#printing)** · **[How it works](#how-it-works)**

## Draw it, fill it, print it

![Drawer Studio with the drawer plan on the left and the filled drawer in 3D on the right](docs/window.png)

1. **Measure** the inside of the drawer, and enter your printer's bed size.
2. **Drag** across the plan to make an area. Drag out of an area to make it bigger, or right-click a square to take it out.
3. **Choose** what goes there. The 3D view follows, tools included.
4. **Download** one area, or everything as a zip with a print list.

An area marked **!** has a problem, such as tools too tall for the drawer to close. Click it
to see what is wrong.

## Bins that are easy to empty

<table>
<tr>
<td width="55%"><img src="docs/bins.jpg" alt="Labelled bins packed together, one of them L-shaped"></td>
<td><b>No sharp corners inside.</b><br><br>The floor curves up into every wall and divider, so screws slide out instead of getting stuck. You set the radius.<br><br>Bins can be rectangles, L or T shapes. Add dividers, a curved scoop at the front, and a label for each compartment.</td>
</tr>
</table>

## A place for every tool

<table>
<tr>
<td width="50%"><img src="docs/sockets.jpg" alt="Sockets standing on labelled posts, and deep sockets lying in troughs"></td>
<td width="50%"><img src="docs/wrenches.jpg" alt="Seven combination wrenches on edge in a labelled rack"></td>
</tr>
<tr>
<td><b>Sockets.</b> On posts, or lying down when the drawer is shallow. 1/4, 3/8 and 1/2 inch drive.</td>
<td><b>Wrenches.</b> On edge to save room, or lying flat.</td>
</tr>
<tr>
<td width="50%"><img src="docs/long.jpg" alt="Five screwdrivers in cradles, with handles at alternate ends"></td>
<td width="50%"><img src="docs/bits.jpg" alt="Holders for screwdriver bits, drills and hex keys"></td>
</tr>
<tr>
<td><b>Screwdrivers and pliers.</b> Screwdriver handles alternate, so more fit side by side.</td>
<td><b>Bits, drills and hex keys.</b> Drills can stand or lie down.</td>
</tr>
</table>

Pick sizes from the lists, in metric or inch. Sockets, wrenches, drills and hex keys get
their size marked beside them.

## Take a photo, get an insert

![An orange insert with pockets cut to the outlines of two wrenches and a pair of pliers, with round-ended cut-outs for fingers](docs/traced.jpg)

For tools that no size chart covers, choose **Traced tools** and click **From a photo**.

![The photo screen: two wrenches on a sheet of paper with their outlines drawn in pink, and boxes for name, thickness and length](docs/photo.png)

1. **Lay** the tools on Letter paper, with space between them. A 3 × 5, 4 × 6 or 5 × 8 inch index card works for small ones.
2. **Photograph** them from straight above, with all four corners of the paper in the picture.
3. **Check** the corners and the outlines the app draws. Drag points, add them, remove them, or straighten a run of them.
4. **Type** each tool's thickness, which a photo can't show. Type its measured length too, for an exact size.

### One tool, or a whole tray

- **One tool:** click a single square and add the tool. The area grows to the fewest squares that hold it, and changes as you turn the tool. Drag it on the plan to move it.
- **A tray:** drag out a bigger area, add your tools, and click **Arrange tools**. Drag them wherever you like. The round handle turns a tool, catching at every 45° and stopping anywhere between.

Nothing is blocked. The app warns you when tools overlap, reach the edge, or an area runs into
another one. Finger holes may overlap, so two tools can share one.

Finger holes can be round, oval or pill-shaped, and you can drag, stretch and turn them.
Traced tools are saved, so you can use them in any drawer. Real-size SVG outlines work too,
such as the ones [Tracefinity](https://github.com/tracefinity/tracefinity) makes.

- **Light matters.** Soft, even light gives the cleanest outlines. Chrome and hard shadows often need a few points fixed by hand.
- **Sharper tracing** is an optional 179 MB download that handles chrome and shadows better. The app fetches it once, when you ask.
- **Photos never leave your PC.**

## Magnets that hold it all still

![A print paused with open pockets, the magnets dropped in, and the finished bin cut away to show a magnet sealed in its floor](docs/magnet.jpg)

Switch on **Magnets in the bases** and enter the size of your magnets. Every piece big enough
gets sealed pockets near its corners, and the app tells you how many magnets you need and the
height to pause the print at.

1. In your slicer, add a pause at that height.
2. When the print pauses, drop the magnets in. A dot of glue keeps them from jumping up to the nozzle.
3. Carry on. The next layers close over them.

Magnets hold only in a steel drawer.

## Get started

### Download for Windows

**[Download DrawerStudio.exe](https://github.com/twelvesec72-cpu/drawer-studio/releases/latest/download/DrawerStudio.exe)**
and open it. That one file is the whole app; there is nothing to install.

Windows may say the publisher is unknown, because the app isn't signed. If so, choose
**More info**, then **Run anyway**.

It needs 64-bit Windows 10 or 11. Your drawer is kept in `%LOCALAPPDATA%\DrawerStudio`;
delete that folder to start fresh. **Save as** keeps as many drawers as you like.

### Build it yourself

You need [Rust](https://rustup.rs), CMake, and Visual Studio Build Tools with the C++
workload. Drawer Studio shares code with
[Case Studio](https://github.com/twelvesec72-cpu/case-studio), which has to sit beside it in a
folder named `containers`:

```
git clone https://github.com/twelvesec72-cpu/case-studio.git containers
git clone https://github.com/twelvesec72-cpu/drawer-studio.git drawers
cd drawers
cargo build --release
```

This makes `target\release\DrawerStudio.exe`.

## Printing

> **Print the test set first.** The fits have been checked on the computer but not yet on
> a printer. **Fit & bins > Save test prints** gives you a small post, slot, hole and
> joint to try. If one is too tight or too loose, change **Looseness**.

| Piece | Tips |
| --- | --- |
| Everything | No supports. The files are already the right way up. |
| Equal pieces | Saved once. The print list says how many to print. |
| Long tool holders | Split to fit the bed, with dovetails to join them. |
| Big bins | Split into separate bins. |
| Magnets | Pause heights are for 0.2 mm layers. The print list explains others. |

**Check your biggest tool first.** Socket widths are the largest that ISO 2725-1:2017 allows,
and hex keys follow DIN ISO 2936. Wrenches, screwdrivers and pliers differ by brand, so those
start from typical sizes.

## How it works

| Folder or file | What it does |
| --- | --- |
| `src/drawer.rs` | The drawer, its areas, and splitting to fit the bed |
| `src/bin.rs`, `src/sockets.rs`, `src/wrenches.rs`, `src/long_tools.rs`, `src/bits.rs` | One kind of piece each |
| `src/photo.rs`, `src/trace.rs` | Finding the paper in a photo, and drawing round the tools on it |
| `src/traced.rs`, `src/library.rs` | Pockets in the shape of traced tools, and where those are kept |
| `src/arrange_view.rs` | Moving and turning traced tools by hand |
| `src/sizes.rs` | How big the tools are, and where the numbers come from |
| `src/app.rs` | The window |
| `tests/` | Random drawers, a stand-in for every tool, and clicks through the window |

Solid geometry is done by [Manifold](https://github.com/elalish/manifold). Tracing uses the
[U²-Net](https://github.com/xuebinqin/U-2-Net) model, or [IS-Net](https://github.com/xuebinqin/DIS)
for Sharper tracing, and was inspired by Tracefinity. To run the checks:

```
cargo test --profile fast
```

<sub>The pictures of drawers and holders are 3D renders of the app's own models. The tools, the
magnets, the red drawer and the tool photo are stand-ins.</sub>

## License

[MIT](LICENSE). The app has other open-source libraries and the Liberation fonts built in.
Their licenses are listed under **Licences** in the app.
