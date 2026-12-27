use super::super::{AttributeValue, BehaviorEventRecord};

/// 式の別名とイベントの行の束縛。内側（exists・first の別名）から外側（母集団の別名）へ探す。
/// `'r` は行の寿命、`'b` は別名と外側の束縛の寿命。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bindings<'r, 'b> {
    alias: &'b str,
    record: &'r BehaviorEventRecord,
    outer: Option<&'b Bindings<'r, 'b>>,
}

impl<'r, 'b> Bindings<'r, 'b> {
    pub(crate) fn root(alias: &'b str, record: &'r BehaviorEventRecord) -> Self {
        Self {
            alias,
            record,
            outer: None,
        }
    }

    /// 内側に 1 つ足した束縛。
    pub(crate) fn bind<'c>(
        &'c self,
        alias: &'c str,
        record: &'r BehaviorEventRecord,
    ) -> Bindings<'r, 'c> {
        Bindings {
            alias,
            record,
            outer: Some(self),
        }
    }

    /// `別名.属性` の値。別名が束縛に無い・属性が無い・`.` の無い名前は `None`。
    pub(crate) fn attribute(&self, path: &str) -> Option<&'r AttributeValue> {
        let (alias, attribute) = path.split_once('.')?;
        let mut current = Some(self);
        while let Some(b) = current {
            if b.alias == alias {
                return b.record.attributes.get(attribute);
            }
            current = b.outer;
        }
        None
    }
}
