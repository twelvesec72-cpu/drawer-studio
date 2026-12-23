//! The small network that tells a tool from its shadow and from glare.
use tract_onnx::pb::{tensor_proto::DataType, ModelProto, TensorProto};
use tract_onnx::prelude::*;
use std::collections::HashMap;

pub type Net = TypedRunnableModel<TypedModel>;

/// The older model names its resizes in a way tract does not read: by size, with the scales left
/// empty. The scales are worked out here from how each step changes the picture's size.
fn scales(p: &mut ModelProto, size: f32) {
    let Some(g) = p.graph.as_mut() else { return };
    let by: HashMap<String, usize> = g.node.iter().enumerate().flat_map(|(i, n)| n.output.iter().map(move |o| (o.clone(), i))).collect();
    let mut wide: HashMap<String, f32> = HashMap::new();
    if let Some(i) = g.input.first() { wide.insert(i.name.clone(), size); }
    let mut new = Vec::new();
    for i in 0..g.node.len() {
        let n = &g.node[i];
        let Some(&w) = n.input.first().and_then(|x| wide.get(x)) else { continue };
        let out = match n.op_type.as_str() {
            "Shape" => continue,
            "MaxPool" => {
                let stride = n.attribute.iter().find(|a| a.name == "strides").and_then(|a| a.ints.first()).copied().unwrap_or(1);
                (w / stride as f32).ceil()
            }
            "Resize" => {
                // Back along the size it asks for, to the layer it was read from.
                let mut at = n.input[3].clone();
                while let Some(m) = by.get(&at).map(|k| &g.node[*k]) {
                    at = m.input[if m.op_type == "Concat" { m.input.len() - 1 } else { 0 }].clone();
                    if m.op_type == "Shape" { break; }
                }
                let to = wide.get(&at).copied().unwrap_or(w);
                new.push((i, to / w));
                to
            }
            _ => w,
        };
        for o in n.output.clone() { wide.insert(o, out); }
    }
    for (i, s) in new {
        let name = format!("scales{i}");
        g.initializer.push(TensorProto { name: name.clone(), dims: vec![4], data_type: DataType::Float as i32, float_data: vec![1.0, 1.0, s, s], ..Default::default() });
        g.node[i].input[2] = name;
        g.node[i].input.truncate(3);
        for a in &mut g.node[i].attribute { if a.s == b"pytorch_half_pixel" { a.s = b"half_pixel".to_vec(); } }
    }
}
pub fn load(bytes: &[u8], size: usize) -> TractResult<Net> {
    let ox = tract_onnx::onnx();
    let mut p = ox.proto_model_for_read(&mut &bytes[..])?;
    let old = p.graph.iter().flat_map(|g| &g.node).any(|n| n.op_type == "Resize" && n.input.len() == 4 && n.attribute.iter().any(|a| a.s == b"pytorch_half_pixel"));
    if old { scales(&mut p, size as f32); }
    let mut m = ox.model_for_proto_model(&p)?.with_input_fact(0, f32::fact([1, 3, size, size]).into())?;
    // Only the first output is wanted; the rest are for training.
    let first = m.output_outlets()?[0];
    m.set_output_outlets(&[first])?;
    m.into_optimized()?.into_runnable()
}
