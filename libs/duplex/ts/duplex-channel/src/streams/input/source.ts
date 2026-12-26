export interface ItemSource {
  ackItem(): void;
}

export interface ResponseSource extends ItemSource {
  cancel(): void;
}
