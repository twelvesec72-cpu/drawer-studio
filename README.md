# Drawer Studio

Fills a tool drawer with 3D-printed bins and tool holders. Enter the drawer's size, draw areas on a plan, choose what goes in each, and download the STLs. Windows, one file, nothing to install.

![The example drawer](docs/window.png)

## How to use it

1. **Drawer & printer:** inside width, depth and usable height, and your printer's bed.
2. **Layout:** drag over empty squares to make an area. Click one to choose it, drag out of it to grow it, right-click a square to take it out. Bins can be an L or a T; holders are rectangles.
3. **What goes here:** pick one of the kinds below.
4. **Download:** one area, or a zip with every STL and a print list. Equal pieces are saved once, with a count.

Print the small set under **Fit & bins > Save test prints** first. If a post or slot is too tight or too loose, change **Looseness**.

| Area | What you get |
| --- | --- |
| Bin | Dividers, a curved front for scooping, a label ledge |
| Sockets | Posts for 1/4, 3/8 and 1/2 inch drive, or troughs for lying down |
| Wrenches | Slots on edge, or channels for lying flat |
| Long tools | Cradles for screwdrivers with alternating handles; slots for pliers |
| Bits and keys | Holes for 1/4 inch bits, drills and hex keys; troughs for drills |

- An area marked **!** has a problem, such as tools too tall for the drawer or too many for the space. Choose it to see which.
- Anything bigger than the bed is split. Holders for long tools are joined by dovetails; bins become separate bins.
- Every piece prints without supports.

## Tool sizes

Socket widths are the largest ISO 2725-1:2017 allows, and hex keys follow DIN ISO 2936. Drills are the usual jobber lengths. Wrenches and pliers differ by brand, so those places are typical sizes: check your biggest one first.

## Building it

Needs Rust, CMake and the Visual Studio build tools, and Case Studio's code beside it at `../containers`.

```
cargo test --profile fast
python release.py
```

MIT licence. `assets/licences.txt` lists everything built in.
